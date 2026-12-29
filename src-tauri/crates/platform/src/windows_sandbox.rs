//! Windows containment for the plugin runtime process.
//!
//! The runtime is created directly inside an AppContainer with no
//! capabilities and inside a constrained Job Object. The AppContainer has no
//! `internetClient` capability, so outbound network access is denied by the
//! kernel. Read-only ACL entries are added for the Node runtime, the runtime
//! bundle and the plugin roots; the host never asks the runtime to write
//! inside those directories.
//!
//! The Job is attached while the child is still suspended and the child is
//! resumed only after `AssignProcessToJobObject` succeeds. There is therefore
//! no interval in which plugin code runs outside the Job. If any containment
//! step fails, the process is terminated and startup fails with the stable
//! `error.plugin.sandbox_unavailable` code instead of running uncontained.

use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::io;
use std::mem::{self, size_of};
use std::os::windows::io::{AsRawHandle, FromRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, LocalFree, SetHandleInformation, ERROR_SUCCESS, HANDLE, HANDLE_FLAG_INHERIT,
    HLOCAL, STILL_ACTIVE, WAIT_FAILED,
};
use windows::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W,
    GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN,
    TRUSTEE_W,
};
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows::Win32::Security::{
    FreeSid, ACL, DACL_SECURITY_INFORMATION, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ACCESS_RIGHTS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
};
#[cfg(test)]
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
#[cfg(test)]
use windows::Win32::System::JobObjects::IsProcessInJob;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_BASIC_LIMIT_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, STARTF_USESTDHANDLES, STARTUPINFOEXW,
    STARTUPINFOW,
};

#[cfg(test)]
use windows::Win32::{
    Foundation::{HWND, LPARAM},
    System::Threading::{GetCurrentProcess, GetProcessId},
    UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
};

use crate::sandbox::{runtime_job_limits, JobLimits};
use crate::windows_spawn_logic::{to_wide_null, windows_command_line, windows_environment_block};

const CONTAINER_NAME: &str = "Flickdash.PluginRuntime";
const HRESULT_ALREADY_EXISTS: i32 = 0x8007_00B7_u32 as i32;

/// Owns the Job Object handle for as long as the runtime it contains runs.
///
/// Dropping it closes the last handle. Because the job is created with
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, that terminates every process still
/// in the job.
pub(crate) struct JobContainment {
    job: HANDLE,
}

// The handle is only passed to Win32 calls and closed in `Drop`; both are
// safe to call from any thread.
unsafe impl Send for JobContainment {}

impl Drop for JobContainment {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.job);
        }
    }
}

impl JobContainment {
    fn create() -> Result<Self, String> {
        let job = unsafe { CreateJobObjectW(None, None::<&PCWSTR>) }
            .map_err(|error| format!("CreateJobObjectW failed: {error}"))?;
        let containment = Self { job };
        let extended = extended_limits(&runtime_job_limits());
        unsafe {
            SetInformationJobObject(
                containment.job,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&extended).cast::<c_void>(),
                mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        }
        .map_err(|error| format!("SetInformationJobObject failed: {error}"))?;
        Ok(containment)
    }

    fn assign(&self, process: HANDLE) -> Result<(), String> {
        unsafe { AssignProcessToJobObject(self.job, process) }
            .map_err(|error| format!("AssignProcessToJobObject failed: {error}"))
    }
}

fn limit_flags(limits: &JobLimits) -> JOB_OBJECT_LIMIT {
    let mut flags =
        JOB_OBJECT_LIMIT(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE.0 | JOB_OBJECT_LIMIT_ACTIVE_PROCESS.0);
    if limits.memory_limit_bytes > 0 {
        flags = JOB_OBJECT_LIMIT(
            flags.0 | JOB_OBJECT_LIMIT_PROCESS_MEMORY.0 | JOB_OBJECT_LIMIT_JOB_MEMORY.0,
        );
    }
    flags
}

fn extended_limits(limits: &JobLimits) -> JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
        BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION {
            LimitFlags: limit_flags(limits),
            ActiveProcessLimit: limits.active_process_limit,
            ..Default::default()
        },
        ProcessMemoryLimit: limits.memory_limit_bytes,
        JobMemoryLimit: limits.memory_limit_bytes,
        ..Default::default()
    }
}

/// Places a freshly spawned runtime child in a constrained Job Object.
///
/// This is retained for the non-AppContainer fallback used by tests and
/// diagnostic runs. The normal Windows path creates the Job before startup
/// and assigns the suspended child before resuming it.
pub(crate) fn adopt(child: &std::process::Child) -> Result<JobContainment, String> {
    let containment = JobContainment::create()?;
    containment.assign(HANDLE(child.as_raw_handle()))?;
    Ok(containment)
}

struct OwnedHandle(HANDLE);

unsafe impl Send for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

impl OwnedHandle {
    fn into_file(self) -> File {
        let handle = self.0;
        mem::forget(self);
        unsafe { File::from_raw_handle(handle.0 as RawHandle) }
    }
}

struct Pipe {
    read: OwnedHandle,
    write: OwnedHandle,
}

fn create_pipe() -> Result<Pipe, String> {
    let mut read = HANDLE::default();
    let mut write = HANDLE::default();
    unsafe { CreatePipe(&mut read, &mut write, None, 0) }
        .map_err(|error| format!("CreatePipe failed: {error}"))?;
    Ok(Pipe {
        read: OwnedHandle(read),
        write: OwnedHandle(write),
    })
}

fn make_inheritable(handle: HANDLE) -> Result<(), String> {
    unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }
        .map_err(|error| format!("SetHandleInformation failed: {error}"))
}

struct AttributeList {
    words: Vec<usize>,
}

impl AttributeList {
    fn new(count: u32) -> Result<Self, String> {
        let mut size = 0usize;
        let _ = unsafe { InitializeProcThreadAttributeList(None, count, None, &mut size) };
        if size == 0 {
            return Err("InitializeProcThreadAttributeList returned an empty size".into());
        }
        let words = (size + size_of::<usize>() - 1) / size_of::<usize>();
        let mut buffer = vec![0usize; words];
        let raw = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast::<c_void>());
        unsafe { InitializeProcThreadAttributeList(Some(raw), count, None, &mut size) }
            .map_err(|error| format!("InitializeProcThreadAttributeList failed: {error}"))?;
        Ok(Self { words: buffer })
    }

    fn raw(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.words.as_mut_ptr().cast::<c_void>())
    }

    fn set(&mut self, attribute: u32, value: *const c_void, size: usize) -> Result<(), String> {
        unsafe {
            UpdateProcThreadAttribute(
                self.raw(),
                0,
                attribute as usize,
                Some(value),
                size,
                None,
                None,
            )
        }
        .map_err(|error| format!("UpdateProcThreadAttribute failed: {error}"))
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.raw());
        }
    }
}

struct OwnedSid(PSID);

impl Drop for OwnedSid {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeSid(self.0);
        }
    }
}

fn ensure_container_profile() -> Result<OwnedSid, String> {
    let name = to_wide_null(OsStr::new(CONTAINER_NAME));
    let display = to_wide_null(OsStr::new("Flickdash Plugin Runtime"));
    let description = to_wide_null(OsStr::new("Flickdash plugin runtime sandbox"));
    let name_ptr = PCWSTR(name.as_ptr());
    // Profile creation can race with another host. The derived SID is
    // deterministic and safe to use with the same zero-capability token.
    let derived = unsafe { DeriveAppContainerSidFromAppContainerName(name_ptr) }.map(OwnedSid);
    let profile = unsafe {
        CreateAppContainerProfile(
            name_ptr,
            PCWSTR(display.as_ptr()),
            PCWSTR(description.as_ptr()),
            None,
        )
    };
    let sid = match profile {
        Ok(sid) => OwnedSid(sid),
        Err(error) if error.code().0 == HRESULT_ALREADY_EXISTS => {
            unsafe { DeriveAppContainerSidFromAppContainerName(name_ptr) }
                .map(OwnedSid)
                .map_err(|error| {
                    format!("DeriveAppContainerSidFromAppContainerName failed: {error}")
                })?
        }
        Err(error) => derived.map_err(|_| format!("CreateAppContainerProfile failed: {error}"))?,
    };
    if (sid.0).0.is_null() {
        return Err("AppContainer SID is null".into());
    }
    Ok(sid)
}

fn acl_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Grants read access to the container SID when the host owns the directory.
///
/// The ACL change can legitimately be denied for read-only system locations
/// such as Program Files, where the default package ACL already grants read
/// access. A failure here can only make the container read less, never more,
/// so it is not a reason to widen the container or fall back to unsandboxed
/// execution.
fn grant_access(path: &Path, sid: PSID, permissions: FILE_ACCESS_RIGHTS) -> Result<(), String> {
    let metadata = match std::fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("stat failed: {error}")),
    };
    let wide = to_wide_null(path.as_os_str());
    let mut dacl: *mut ACL = null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let status = unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(wide.as_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut dacl),
            None,
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("GetNamedSecurityInfoW failed: {status:?}"));
    }

    let result = (|| -> Result<(), String> {
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: permissions.0,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: if metadata.is_dir() {
                SUB_CONTAINERS_AND_OBJECTS_INHERIT
            } else {
                NO_INHERITANCE
            },
            Trustee: TRUSTEE_W {
                pMultipleTrustee: null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: PWSTR(sid.0.cast::<u16>()),
            },
        };
        let mut new_acl: *mut ACL = null_mut();
        let old_acl = if dacl.is_null() {
            None
        } else {
            Some(dacl as *const ACL)
        };
        let status = unsafe { SetEntriesInAclW(Some(&[entry]), old_acl, &mut new_acl) };
        if status != ERROR_SUCCESS {
            return Err(format!("SetEntriesInAclW failed: {status:?}"));
        }
        let status = unsafe {
            SetNamedSecurityInfoW(
                PCWSTR(wide.as_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(new_acl as *const ACL),
                None,
            )
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(new_acl.cast::<c_void>())));
        }
        if status != ERROR_SUCCESS {
            return Err(format!("setting the read ACL failed: {status:?}"));
        }
        Ok(())
    })();

    unsafe {
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
    }
    result
}

fn windows_error(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

/// Grants the runtime AppContainer read access to an installed plugin tree.
///
/// A plugin directory is prepared under `plugin-staging` and then moved into
/// `plugins/`. Windows keeps the ACL inherited from the old location across
/// the rename, so the container SID ACE that covers `plugins/` never reaches
/// the moved tree. Granting the tree explicitly before the runtime spawns
/// keeps a later-installed extension from failing with EPERM on open.
pub fn grant_plugin_read_access(path: &Path) -> Result<(), String> {
    let sid = ensure_container_profile()?;
    grant_access(path, sid.0, FILE_GENERIC_READ)?;
    let mut pending = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let entry_path = entry.path();
            grant_access(&entry_path, sid.0, FILE_GENERIC_READ)?;
            if entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
                pending.push(entry_path);
            }
        }
    }
    Ok(())
}

/// A runtime process created inside an AppContainer and a Job Object.
pub struct WindowsProcess {
    process: OwnedHandle,
    stdin: Option<File>,
    stdout: Option<File>,
    stderr: Option<File>,
    _job: JobContainment,
}

impl WindowsProcess {
    pub fn take_stdin(&mut self) -> Option<File> {
        self.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<File> {
        self.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<File> {
        self.stderr.take()
    }

    pub fn kill(&mut self) -> io::Result<()> {
        unsafe { TerminateProcess(self.process.0, 1) }.map_err(windows_error)
    }

    pub fn wait(&mut self) -> io::Result<()> {
        let result = unsafe { WaitForSingleObject(self.process.0, INFINITE) };
        if result == WAIT_FAILED {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn try_wait(&mut self) -> io::Result<Option<()>> {
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(self.process.0, &mut code) }.map_err(windows_error)?;
        if code == STILL_ACTIVE.0 as u32 {
            Ok(None)
        } else {
            Ok(Some(()))
        }
    }
}

/// Starts Node in an AppContainer with no capabilities and a constrained Job.
pub fn spawn_appcontainer(
    program: &Path,
    args: &[OsString],
    read_roots: &[PathBuf],
    local_app_data: &Path,
) -> Result<WindowsProcess, String> {
    // CreateProcessW needs LOCALAPPDATA to construct the low-box
    // environment. Its location belongs to Flickdash's data directory.
    std::fs::create_dir_all(local_app_data)
        .map_err(|error| format!("isolated LOCALAPPDATA could not be created: {error}"))?;
    let job = JobContainment::create()?;
    let sid = ensure_container_profile()?;

    let mut roots: Vec<PathBuf> = read_roots.iter().map(|path| acl_path(path)).collect();
    roots.sort();
    roots.dedup();
    for root in roots {
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        let root = acl_path(&root);
        // The container has no fallback path; failing to add a read ACE only
        // reduces what the runtime can read.
        let _ = grant_access(&root, sid.0, FILE_GENERIC_READ);
    }
    if let Some(parent) = program.parent() {
        let parent = acl_path(parent);
        let execute = FILE_ACCESS_RIGHTS(FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0);
        // Program Files and similar system locations commonly already grant
        // package read access, and a standard user may lack WRITE_DAC there.
        let _ = grant_access(&parent, sid.0, execute);
    }

    let stdin_pipe = create_pipe()?;
    let stdout_pipe = create_pipe()?;
    let stderr_pipe = create_pipe()?;
    make_inheritable(stdin_pipe.read.0)?;
    make_inheritable(stdout_pipe.write.0)?;
    make_inheritable(stderr_pipe.write.0)?;

    let security_capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let mut attributes = AttributeList::new(2)?;
    attributes.set(
        PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
        (&security_capabilities as *const SECURITY_CAPABILITIES).cast::<c_void>(),
        size_of::<SECURITY_CAPABILITIES>(),
    )?;
    let inherited_handles = [stdin_pipe.read.0, stdout_pipe.write.0, stderr_pipe.write.0];
    attributes.set(
        PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
        inherited_handles.as_ptr().cast::<c_void>(),
        size_of::<[HANDLE; 3]>(),
    )?;

    let mut environment_vars = Vec::new();
    for key in ["SystemRoot", "WINDIR"] {
        if let Ok(value) = std::env::var(key) {
            environment_vars.push((key, value));
        }
    }
    environment_vars.push((
        "LOCALAPPDATA",
        local_app_data.to_string_lossy().into_owned(),
    ));
    let environment = windows_environment_block(&environment_vars);
    let program_wide = to_wide_null(program.as_os_str());
    let mut command_line = windows_command_line(program.as_os_str(), args);

    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = stdin_pipe.read.0;
    startup.StartupInfo.hStdOutput = stdout_pipe.write.0;
    startup.StartupInfo.hStdError = stderr_pipe.write.0;
    startup.lpAttributeList = attributes.raw();

    let flags = PROCESS_CREATION_FLAGS(
        CREATE_SUSPENDED.0
            | CREATE_NO_WINDOW.0
            | CREATE_UNICODE_ENVIRONMENT.0
            | EXTENDED_STARTUPINFO_PRESENT.0,
    );
    let mut process_info = PROCESS_INFORMATION::default();
    let created = unsafe {
        CreateProcessW(
            PCWSTR(program_wide.as_ptr()),
            Some(PWSTR(command_line.as_mut_ptr())),
            None,
            None,
            true,
            flags,
            Some(environment.as_ptr().cast::<c_void>()),
            PCWSTR::null(),
            &startup as *const STARTUPINFOEXW as *const STARTUPINFOW,
            &mut process_info,
        )
    };
    created.map_err(|error| format!("CreateProcessW failed: {error}"))?;

    let process_handle = OwnedHandle(process_info.hProcess);
    let thread_handle = OwnedHandle(process_info.hThread);
    if let Err(error) = job.assign(process_handle.0) {
        unsafe {
            let _ = TerminateProcess(process_handle.0, 1);
        }
        return Err(error);
    }
    if unsafe { ResumeThread(thread_handle.0) } == u32::MAX {
        unsafe {
            let _ = TerminateProcess(process_handle.0, 1);
        }
        return Err("ResumeThread failed".into());
    }

    drop(stdin_pipe.read);
    drop(stdout_pipe.write);
    drop(stderr_pipe.write);
    let stdin = stdin_pipe.write.into_file();
    let stdout = stdout_pipe.read.into_file();
    let stderr = stderr_pipe.read.into_file();

    Ok(WindowsProcess {
        process: process_handle,
        stdin: Some(stdin),
        stdout: Some(stdout),
        stderr: Some(stderr),
        _job: job,
    })
}

#[cfg(test)]
impl JobContainment {
    /// Whether `child` is a member of this job. Only used by tests.
    pub(crate) fn contains(&self, child: &std::process::Child) -> bool {
        let mut inside = windows::core::BOOL(0);
        let result =
            unsafe { IsProcessInJob(HANDLE(child.as_raw_handle()), Some(self.job), &mut inside) };
        result.is_ok() && inside.as_bool()
    }
}

#[cfg(test)]
mod probe {
    //! The Windows isolation probe.
    //!
    //! The probe starts real processes inside the AppContainer and the Job
    //! Object and asks the operating system what they can reach. Every
    //! answer comes from Windows, not from a mock.

    use super::*;
    use std::collections::BTreeMap;
    use std::io::Read;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;
    use windows::core::BOOL;

    /// The script that runs inside the container. It prints one
    /// `key=value` line per check.
    const PROBE_SCRIPT: &str = r#"
const fs = require('fs');
const net = require('net');
const path = require('path');

const [pluginFile, runtimeFile, nodeExe, dataDir, userFile, port] =
  process.argv.slice(1);
const lines = [];
const record = (key, value) => lines.push(key + '=' + value);

const canRead = (file) => {
  try { fs.closeSync(fs.openSync(file, "r")); return 1; } catch (error) { return 0; }
};
const canWrite = (file) => {
  try { fs.writeFileSync(file, 'probe'); return 1; } catch (error) { return 0; }
};
const canList = (directory) => {
  try { fs.readdirSync(directory).length; return 1; } catch (error) { return 0; }
};

record(
  'env',
  Object.keys(process.env)
    .sort()
    .map((key) => key + '=' + process.env[key])
    .join(';'),
);
record('read_plugin', canRead(pluginFile));
record('read_runtime', canRead(runtimeFile));
record('read_node', canRead(nodeExe));
record('read_user', canRead(userFile));
record('list_plugin', canList(path.dirname(pluginFile)));
record('write_plugin', canWrite(pluginFile + '.probe'));
record('write_data', canWrite(dataDir + '/probe.txt'));
record('write_user', canWrite(userFile + '.probe'));

const tryConnect = (host, target) => new Promise((resolve) => {
  let settled = false;
  const done = (value) => {
    if (settled) return;
    settled = true;
    try { socket.destroy(); } catch (error) {}
    resolve(value);
  };
  const socket = net.connect({ host: host, port: target });
  // A pending connection is not covered by the socket timeout, so the
  // answer needs a timer of its own.
  const timer = setTimeout(() => done(0), 3000);
  socket.on('connect', () => done(1));
  socket.on('error', () => done(0));
  socket.on('close', () => { clearTimeout(timer); done(0); });
});

(async () => {
  record('net_loopback', await tryConnect('127.0.0.1', Number(port)));
  console.log(lines.join('\n'));
  process.exit(0);
})();
"#;

    /// The script that tries to start a child process inside the container.
    const SPAWN_SCRIPT: &str = r#"
const cp = require('child_process');
require('fs').writeSync(1, 'ready\n');
let reported = false;
const report = (value) => {
  if (reported) return;
  reported = true;
  console.log(value);
  process.exit(0);
};
try {
  const child = cp.spawn(process.execPath, ['-e', '0']);
  child.on('error', (error) => report('error:' + (error.code || error.message)));
  child.on('exit', () => report('exit'));
} catch (error) {
  report('throw:' + (error.code || error.message));
}
setTimeout(() => report('timeout'), 4000);
"#;

    static VISIBLE_WINDOWS: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "system" fn count_window(window: HWND, parameter: LPARAM) -> BOOL {
        let mut process_id = 0u32;
        unsafe {
            GetWindowThreadProcessId(window, Some(&mut process_id));
        }
        if process_id == parameter.0 as u32 && unsafe { IsWindowVisible(window) }.as_bool() {
            VISIBLE_WINDOWS.fetch_add(1, Ordering::SeqCst);
        }
        BOOL(1)
    }

    /// The number of visible top-level windows the process owns.
    fn visible_windows(process_id: u32) -> usize {
        VISIBLE_WINDOWS.store(0, Ordering::SeqCst);
        unsafe {
            let _ = EnumWindows(Some(count_window), LPARAM(process_id as isize));
        }
        VISIBLE_WINDOWS.load(Ordering::SeqCst)
    }

    /// Every Node installation that can be started on this machine.
    fn node_candidates() -> Vec<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(value) = std::env::var_os("FLICKDASH_NODE") {
            candidates.push(PathBuf::from(value));
        }
        if let Some(value) = std::env::var_os("PATH") {
            for directory in std::env::split_paths(&value) {
                let candidate = directory.join("node.exe");
                if candidate.is_file() {
                    candidates.push(candidate);
                }
            }
        }
        candidates.push(PathBuf::from(r"C:\Program Files\nodejs\node.exe"));
        candidates.retain(|candidate| candidate.is_file());
        candidates.sort();
        candidates.dedup();
        candidates
    }

    fn node_path() -> Option<PathBuf> {
        node_candidates().into_iter().next()
    }

    /// The names of the processes that are running right now.
    fn process_names() -> Vec<String> {
        unsafe {
            let snapshot = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                Ok(snapshot) => snapshot,
                Err(_) => return Vec::new(),
            };
            let _guard = OwnedHandle(snapshot);
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut names = Vec::new();
            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let name = entry
                        .szExeFile
                        .iter()
                        .position(|unit| *unit == 0)
                        .unwrap_or(entry.szExeFile.len());
                    names.push(String::from_utf16_lossy(&entry.szExeFile[..name]));
                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            names
        }
    }

    fn node_process_count() -> usize {
        process_names()
            .iter()
            .filter(|name| name.eq_ignore_ascii_case("node.exe"))
            .count()
    }

    /// The directories the probe uses. They mirror the layout of a real
    /// installation: a plugin directory, a plugin data directory, the
    /// runtime directory and a directory that stands in for the profile of
    /// the user.
    struct Fixture {
        plugin_dir: PathBuf,
        data_dir: PathBuf,
        runtime_dir: PathBuf,
        local_app_data: PathBuf,
        user_dir: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|value| value.as_nanos())
                .unwrap_or_default();
            let root = std::env::temp_dir().join(format!(
                "flickdash-appcontainer-probe-{}-{stamp}",
                std::process::id()
            ));
            let fixture = Fixture {
                plugin_dir: root.join("plugin-dir"),
                data_dir: root.join("data-dir"),
                runtime_dir: root.join("runtime-dir"),
                local_app_data: root.join("local-app-data"),
                user_dir: root.join("user-home"),
            };
            for directory in [
                &fixture.plugin_dir,
                &fixture.data_dir,
                &fixture.runtime_dir,
                &fixture.local_app_data,
                &fixture.user_dir,
            ] {
                std::fs::create_dir_all(directory).expect("create fixture directory");
            }
            std::fs::write(fixture.plugin_dir.join("plugin.txt"), b"plugin").expect("plugin file");
            std::fs::write(fixture.runtime_dir.join("runtime.txt"), b"runtime")
                .expect("runtime file");
            std::fs::write(fixture.user_dir.join("secret.txt"), b"secret").expect("user file");
            fixture
        }

        fn read_roots(&self) -> Vec<PathBuf> {
            vec![
                self.plugin_dir.clone(),
                self.data_dir.clone(),
                self.runtime_dir.clone(),
            ]
        }

        fn arguments(&self, node: &Path, port: u16) -> Vec<OsString> {
            vec![
                OsString::from("-e"),
                OsString::from(PROBE_SCRIPT),
                OsString::from(self.plugin_dir.join("plugin.txt")),
                OsString::from(self.runtime_dir.join("runtime.txt")),
                OsString::from(node),
                OsString::from(&self.data_dir),
                OsString::from(self.user_dir.join("secret.txt")),
                OsString::from(port.to_string()),
            ]
        }
    }

    fn parse(stdout: &str) -> BTreeMap<String, String> {
        stdout
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    fn exit_code(child: &WindowsProcess) -> u32 {
        let mut code = 0;
        unsafe { GetExitCodeProcess(child.process.0, &mut code) }
            .expect("query the probe's exit code");
        code
    }

    /// Reads both streams of a child, but never waits forever for them.
    fn read_with_timeout(child: &mut WindowsProcess, timeout: Duration) -> (String, String) {
        let stdout = child.take_stdout();
        let stderr = child.take_stderr();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut out = String::new();
            let mut err = String::new();
            if let Some(mut handle) = stdout {
                let _ = handle.read_to_string(&mut out);
            }
            if let Some(mut handle) = stderr {
                let _ = handle.read_to_string(&mut err);
            }
            let _ = sender.send((out, err));
        });
        let streams = receiver
            .recv_timeout(timeout)
            .expect("probe output timed out");
        unsafe { WaitForSingleObject(child.process.0, 2_000) };
        streams
    }

    /// Runs the probe inside the container and returns its answers.
    fn run(fixture: &Fixture) -> BTreeMap<String, String> {
        run_with(fixture, &[])
    }

    /// Runs the probe inside the container with additional Node arguments.
    fn run_with(fixture: &Fixture, extra: &[OsString]) -> BTreeMap<String, String> {
        let node = node_path().expect("node on this machine");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listener");
        let port = listener.local_addr().expect("address").port();
        let mut arguments = extra.to_vec();
        arguments.extend(fixture.arguments(&node, port));
        let mut child = spawn_appcontainer(
            &node,
            &arguments,
            &fixture.read_roots(),
            &fixture.local_app_data,
        )
        .expect("the container starts the probe");
        let (stdout, stderr) = read_with_timeout(&mut child, Duration::from_secs(30));
        assert_eq!(exit_code(&child), 0, "the probe failed: {stderr}");
        assert!(!stdout.trim().is_empty(), "the probe produced no output");
        parse(&stdout)
    }

    /// The path of the built runtime bundle of this repository.
    fn repository_runtime() -> Option<PathBuf> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let runtime = manifest
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            .map(|root| root.join("plugin-runtime").join("dist").join("runtime.cjs"));
        runtime.filter(|path| path.is_file())
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_container_limits_what_the_runtime_can_reach() {
        let fixture = Fixture::new();
        let answers = run(&fixture);

        assert_eq!(answers.get("read_plugin").map(String::as_str), Some("1"));
        assert_eq!(answers.get("read_runtime").map(String::as_str), Some("1"));
        assert_eq!(answers.get("read_node").map(String::as_str), Some("1"));
        assert_eq!(answers.get("list_plugin").map(String::as_str), Some("1"));

        assert_eq!(answers.get("read_user").map(String::as_str), Some("0"));
        assert_eq!(answers.get("write_plugin").map(String::as_str), Some("0"));
        assert_eq!(answers.get("write_data").map(String::as_str), Some("0"));
        assert_eq!(answers.get("write_user").map(String::as_str), Some("0"));

        assert_eq!(answers.get("net_loopback").map(String::as_str), Some("0"));

        // Windows rewrites the local application data of a low-box token
        // and adds its own temporary directory below it. Nothing else of
        // the host is visible.
        let environment = answers.get("env").cloned().unwrap_or_default();
        let variables: BTreeMap<String, String> = environment
            .split(';')
            .filter_map(|entry| entry.split_once('='))
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert_eq!(
            variables.keys().cloned().collect::<Vec<_>>(),
            vec![
                "LOCALAPPDATA".to_string(),
                "SystemRoot".to_string(),
                "TEMP".to_string(),
                "TMP".to_string(),
                "WINDIR".to_string(),
            ]
        );
        let local = fixture.local_app_data.to_string_lossy().into_owned();
        for key in ["LOCALAPPDATA", "TEMP", "TMP"] {
            let value = variables.get(key).cloned().unwrap_or_default();
            assert!(
                value.starts_with(&local),
                "{key} does not point into the isolated directory: {value}"
            );
        }
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_node_permission_model_limits_the_runtime_to_the_granted_roots() {
        let fixture = Fixture::new();
        let extra = vec![
            OsString::from("--permission"),
            OsString::from(format!(
                "--allow-fs-read={}",
                fixture.plugin_dir.to_string_lossy()
            )),
            OsString::from(format!(
                "--allow-fs-read={}",
                fixture.runtime_dir.to_string_lossy()
            )),
        ];
        let answers = run_with(&fixture, &extra);

        assert_eq!(answers.get("read_plugin").map(String::as_str), Some("1"));
        assert_eq!(answers.get("read_runtime").map(String::as_str), Some("1"));
        // Files outside the Node allow-list remain inaccessible.
        assert_eq!(answers.get("read_user").map(String::as_str), Some("0"));
        assert_eq!(answers.get("read_node").map(String::as_str), Some("0"));
        assert_eq!(answers.get("write_plugin").map(String::as_str), Some("0"));
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_runtime_has_no_console_window() {
        let fixture = Fixture::new();
        let node = node_path().expect("node on this machine");
        let mut child = spawn_appcontainer(
            &node,
            &[
                OsString::from("-e"),
                OsString::from("setTimeout(() => {}, 4000)"),
            ],
            &fixture.read_roots(),
            &fixture.local_app_data,
        )
        .expect("the container starts the runtime");
        let process_id = unsafe { GetProcessId(child.process.0) };
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            exit_code(&child),
            STILL_ACTIVE.0 as u32,
            "Node must be running"
        );
        assert_eq!(
            visible_windows(process_id),
            0,
            "the runtime must not own a console window"
        );
        child.kill().expect("kill");
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_container_cannot_start_a_child_process() {
        let fixture = Fixture::new();
        let node = node_path().expect("node on this machine");
        let before = node_process_count();
        let mut child = spawn_appcontainer(
            &node,
            &[OsString::from("-e"), OsString::from(SPAWN_SCRIPT)],
            &fixture.read_roots(),
            &fixture.local_app_data,
        )
        .expect("the container starts the probe");
        std::thread::sleep(Duration::from_secs(6));
        let during = node_process_count();
        let _ = child.kill();
        let (stdout, stderr) = read_with_timeout(&mut child, Duration::from_secs(5));
        assert!(
            stdout.lines().any(|line| line == "ready"),
            "Node did not run: {stderr}"
        );
        assert!(!stdout.lines().any(|line| line == "exit"), "a child ran");
        std::thread::sleep(Duration::from_millis(800));
        let after = node_process_count();
        assert!(
            during <= before + 1,
            "the container started another process: {during} node processes, {before} before"
        );
        assert!(
            after <= before,
            "a node process survived the container: {after} node processes, {before} before"
        );
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_node_permission_model_denies_child_processes() {
        let fixture = Fixture::new();
        let node = node_path().expect("node on this machine");
        let mut child = spawn_appcontainer(
            &node,
            &[
                OsString::from("--permission"),
                OsString::from("-e"),
                OsString::from(SPAWN_SCRIPT),
            ],
            &fixture.read_roots(),
            &fixture.local_app_data,
        )
        .expect("the container starts the probe");
        let (stdout, stderr) = read_with_timeout(&mut child, Duration::from_secs(20));
        assert_eq!(exit_code(&child), 0, "Node failed: {stderr}");
        assert!(
            stdout.contains("ERR_ACCESS_DENIED"),
            "the permission model did not deny the child process: {stdout:?} {stderr:?}"
        );
        assert!(!stdout.contains("exit"), "the child process ran");
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_job_closes_with_the_runtime() {
        let fixture = Fixture::new();
        let node = node_path().expect("node on this machine");
        let before = node_process_count();
        let mut child = spawn_appcontainer(
            &node,
            &[
                OsString::from("-e"),
                OsString::from("setTimeout(() => {}, 10000)"),
            ],
            &fixture.read_roots(),
            &fixture.local_app_data,
        )
        .expect("the container starts the runtime");
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(
            exit_code(&child),
            STILL_ACTIVE.0 as u32,
            "Node must be running"
        );
        assert_eq!(node_process_count(), before + 1);
        child.kill().expect("kill");
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(
            node_process_count(),
            before,
            "the runtime survived the end of its job"
        );
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn every_installed_node_runs_in_the_container() {
        let fixture = Fixture::new();
        let candidates = node_candidates();
        assert!(!candidates.is_empty(), "no node installation was found");
        for candidate in candidates {
            let mut child = spawn_appcontainer(
                &candidate,
                &[OsString::from("-e"), OsString::from("console.log('ready')")],
                &fixture.read_roots(),
                &fixture.local_app_data,
            )
            .unwrap_or_else(|error| panic!("{} did not start: {error}", candidate.display()));
            let (stdout, stderr) = read_with_timeout(&mut child, Duration::from_secs(20));
            assert_eq!(exit_code(&child), 0, "Node failed: {stderr}");
            assert!(
                stdout.contains("ready"),
                "{} did not run: {stdout:?} {stderr:?}",
                candidate.display()
            );
        }
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_runtime_bundle_starts_in_the_container() {
        let Some(runtime) = repository_runtime() else {
            panic!("the runtime bundle is not built");
        };
        let fixture = Fixture::new();
        let node = node_path().expect("node on this machine");
        let runtime_text = runtime.to_string_lossy().into_owned();
        let mut child = spawn_appcontainer(
            &node,
            &[
                OsString::from("--permission"),
                OsString::from(format!("--allow-fs-read={runtime_text}")),
                OsString::from("--preserve-symlinks-main"),
                OsString::from(runtime_text),
            ],
            &[
                runtime.parent().expect("runtime parent").to_path_buf(),
                fixture.plugin_dir.clone(),
            ],
            &fixture.local_app_data,
        )
        .expect("the container starts the runtime");
        // Closing the standard input ends the protocol loop of the runtime.
        drop(child.take_stdin());
        let (stdout, stderr) = read_with_timeout(&mut child, Duration::from_secs(30));
        assert_eq!(exit_code(&child), 0, "the runtime failed: {stderr}");
        assert!(
            stderr.trim().is_empty(),
            "the runtime reported an error: {stderr}"
        );
        assert!(stdout.trim().is_empty(), "the runtime wrote to stdout");
    }

    #[test]
    #[ignore = "requires native Windows, Node 20+ and a built runtime; run serially"]
    fn the_container_starts_inside_a_nested_job() {
        // A terminal or an editor can put the application into a job of its
        // own. Windows nests the job of the runtime below it.
        unsafe {
            let outer = CreateJobObjectW(None, None::<&PCWSTR>).expect("outer job");
            let _guard = OwnedHandle(outer);
            AssignProcessToJobObject(outer, GetCurrentProcess())
                .expect("assign the test process to the outer job");
        }
        let fixture = Fixture::new();
        let answers = run(&fixture);
        assert_eq!(answers.get("read_plugin").map(String::as_str), Some("1"));
        assert_eq!(answers.get("read_user").map(String::as_str), Some("0"));
    }
}
