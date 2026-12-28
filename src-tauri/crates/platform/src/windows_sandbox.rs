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
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_BASIC_LIMIT_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
#[cfg(test)]
use windows::Win32::System::JobObjects::IsProcessInJob;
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

use crate::sandbox::{runtime_job_limits, JobLimits};
use crate::windows_spawn_logic::{
    to_wide_null, windows_command_line, windows_environment_block,
};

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
    let mut flags = JOB_OBJECT_LIMIT(
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE.0 | JOB_OBJECT_LIMIT_ACTIVE_PROCESS.0,
    );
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
    unsafe {
        SetHandleInformation(
            handle,
            HANDLE_FLAG_INHERIT.0,
            HANDLE_FLAG_INHERIT,
        )
    }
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
    let profile = unsafe {
        CreateAppContainerProfile(
            name_ptr,
            PCWSTR(display.as_ptr()),
            PCWSTR(description.as_ptr()),
            None,
        )
    };
    let sid = match profile {
        Ok(sid) => sid,
        Err(error) if error.code().0 == HRESULT_ALREADY_EXISTS => unsafe {
            DeriveAppContainerSidFromAppContainerName(name_ptr)
        }
        .map_err(|error| format!("DeriveAppContainerSidFromAppContainerName failed: {error}"))?,
        Err(error) => return Err(format!("CreateAppContainerProfile failed: {error}")),
    };
    if sid.0.is_null() {
        return Err("AppContainer SID is null".into());
    }
    Ok(OwnedSid(sid))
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
fn grant_access(
    path: &Path,
    sid: PSID,
    permissions: FILE_ACCESS_RIGHTS,
) -> Result<(), String> {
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
) -> Result<WindowsProcess, String> {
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
    let inherited_handles = [
        stdin_pipe.read.0,
        stdout_pipe.write.0,
        stderr_pipe.write.0,
    ];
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
        let result = unsafe {
            IsProcessInJob(
                HANDLE(child.as_raw_handle()),
                Some(self.job),
                &mut inside,
            )
        };
        result.is_ok() && inside.as_bool()
    }
}
