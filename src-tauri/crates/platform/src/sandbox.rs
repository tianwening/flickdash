//! Operating-system sandboxing for the plugin runtime child process.
//!
//! The Node runtime is never trusted on its own: JavaScript VM boundaries are
//! not a security boundary. On macOS the runtime is wrapped with Seatbelt so
//! the process cannot write outside standard streams, cannot open network
//! sockets, and cannot read user files outside the runtime, the Node
//! installation and the plugin roots it was started with.
//!
//! On every platform where Node.js 20+ is available, the runtime is also
//! started with Node's permission model: reads are limited to the runtime and
//! plugin roots, writes are denied, and child processes, workers, native addons
//! and WASI stay disabled. Windows also starts the runtime inside an
//! AppContainer and a Job Object, but that path still needs real-machine
//! verification before third-party installation is opened.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::process::Command;

#[cfg(target_os = "windows")]
use crate::windows_sandbox;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSandbox {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

fn parse_node_version(raw: &str) -> Option<(u32, u32)> {
    let value = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    Some((major, minor))
}

fn node_version(node: &Path) -> Option<(u32, u32)> {
    let output = Command::new(node).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_node_version(&String::from_utf8_lossy(&output.stdout))
}

/// The spelling of Node's permission-model flag depends on the runtime.
///
/// v20 introduced `--experimental-permission`; v22.13, v23.5 and v24+ use the
/// stable `--permission` name. Node below v20 has no permission model.
fn permission_flag(version: Option<(u32, u32)>) -> Option<&'static str> {
    let (major, minor) = version?;
    match (major, minor) {
        (24.., _) | (23, 5..) | (22, 13..) => Some("--permission"),
        (20..=23, _) => Some("--experimental-permission"),
        _ => None,
    }
}

fn canonical(path: &Path) -> PathBuf {
    let value = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    #[cfg(target_os = "windows")]
    {
        // Windows canonicalizes a path to the extended-length prefix. Node
        // keeps the allow-list of its permission model in the plain
        // spelling, so the prefix would put every path outside the list.
        if let Some(raw) = value.to_str() {
            if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{rest}"));
            }
            if let Some(rest) = raw.strip_prefix(r"\\?\") {
                return PathBuf::from(rest);
            }
        }
    }
    value
}

fn node_permission_args(node: &Path, runtime: &Path, read_roots: &[PathBuf]) -> Vec<OsString> {
    let Some(flag) = permission_flag(node_version(node)) else {
        return Vec::new();
    };
    let runtime = canonical(runtime);
    let mut roots = vec![runtime];
    roots.extend(read_roots.iter().map(|path| canonical(path)));
    roots.sort();
    roots.dedup();
    let mut args = vec![OsString::from(flag)];
    for root in roots {
        let Some(root) = root.to_str() else {
            continue;
        };
        // Node treats commas in an allow-list value as separators. A path that
        // contains one cannot be represented safely here, so it is left out
        // rather than widening the allow-list.
        if root.is_empty() || root.contains(',') {
            continue;
        }
        args.push(OsString::from(format!("--allow-fs-read={root}")));
    }
    args
}

#[cfg(target_os = "macos")]
pub fn runtime_sandbox(
    node: &Path,
    runtime: &Path,
    read_roots: &[PathBuf],
) -> Option<RuntimeSandbox> {
    let node = canonical(node);
    let runtime = canonical(runtime);
    let permission = node_permission_args(&node, &runtime, read_roots);
    let program = PathBuf::from("/usr/bin/sandbox-exec");
    if !sandbox_enabled(std::env::var("FLICKDASH_PLUGIN_SANDBOX").ok().as_deref())
        || !program.is_file()
    {
        if permission.is_empty() {
            return None;
        }
        let mut args = permission;
        args.push(runtime.into_os_string());
        return Some(RuntimeSandbox {
            program: node,
            args,
        });
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let profile = seatbelt_profile(&node, &runtime, read_roots, home.as_deref());
    let mut args = vec![
        OsString::from("-p"),
        OsString::from(profile),
        node.into_os_string(),
    ];
    args.extend(permission);
    args.push(runtime.into_os_string());
    Some(RuntimeSandbox { program, args })
}

#[cfg(target_os = "windows")]
pub fn runtime_sandbox(
    node: &Path,
    runtime: &Path,
    read_roots: &[PathBuf],
) -> Option<RuntimeSandbox> {
    let node = canonical(node);
    let runtime = canonical(runtime);
    let mut args = node_permission_args(&node, &runtime, read_roots);
    // An AppContainer may read the runtime bundle but cannot list the
    // directories above it. Node resolves the main module to its real path
    // before it starts, and that walk reaches the drive root and fails with
    // `EPERM`. The flag keeps the loader on the path the host granted.
    if !sandbox_enabled(std::env::var("FLICKDASH_PLUGIN_SANDBOX").ok().as_deref())
        && args.is_empty()
    {
        return None;
    }
    args.push(OsString::from("--preserve-symlinks-main"));
    args.push(runtime.into_os_string());
    Some(RuntimeSandbox {
        program: node,
        args,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn runtime_sandbox(
    node: &Path,
    runtime: &Path,
    read_roots: &[PathBuf],
) -> Option<RuntimeSandbox> {
    let node = canonical(node);
    let runtime = canonical(runtime);
    let mut args = node_permission_args(&node, &runtime, read_roots);
    if args.is_empty() {
        return None;
    }
    args.push(runtime.into_os_string());
    Some(RuntimeSandbox {
        program: node,
        args,
    })
}

/// The sandbox is on by default on every platform and can be turned off
/// explicitly for diagnostics with `FLICKDASH_PLUGIN_SANDBOX=off`.
pub fn sandbox_enabled(value: Option<&str>) -> bool {
    !matches!(
        value.map(|raw| raw.trim().to_ascii_lowercase()).as_deref(),
        Some("off") | Some("0") | Some("false") | Some("none")
    )
}

/// Limits applied to the Windows Job Object that contains the runtime.
///
/// Kept as plain data so the policy can be checked on every platform; the
/// Win32 binding in `windows_sandbox` only translates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobLimits {
    /// At most one process may be active in the job: the runtime itself.
    pub active_process_limit: u32,
    /// Process and job memory ceiling in bytes; zero would disable it.
    pub memory_limit_bytes: usize,
}

/// The single source of the Windows containment limits.
pub fn runtime_job_limits() -> JobLimits {
    JobLimits {
        active_process_limit: 1,
        memory_limit_bytes: 1024 * 1024 * 1024,
    }
}

/// Attaches operating-system containment to a freshly spawned runtime process.
///
/// The returned guard is opaque and must be kept alive for as long as the
/// process runs: dropping it releases the containment (on Windows, closing
/// the Job Object terminates whatever is left inside). On platforms whose
/// sandbox is applied before `exec` there is nothing to attach and the guard
/// is empty.
#[cfg(target_os = "windows")]
pub fn runtime_containment(child: &Child) -> Result<Box<dyn std::any::Any + Send>, String> {
    if !sandbox_enabled(std::env::var("FLICKDASH_PLUGIN_SANDBOX").ok().as_deref()) {
        return Ok(Box::new(()));
    }
    windows_sandbox::adopt(child).map(|job| Box::new(job) as Box<dyn std::any::Any + Send>)
}

#[cfg(target_os = "windows")]
pub use crate::windows_sandbox::{
    grant_plugin_read_access, spawn_appcontainer as spawn_windows_runtime, WindowsProcess,
};

/// See the Windows variant; this platform has no post-spawn containment.
#[cfg(not(target_os = "windows"))]
pub fn runtime_containment(_child: &Child) -> Result<Box<dyn std::any::Any + Send>, String> {
    Ok(Box::new(()))
}

/// Builds the Seatbelt profile used for the plugin runtime process.
///
/// Rules are ordered from broad to specific: reading is allowed for system
/// libraries, then data reads under user-controlled locations are denied, and
/// finally the runtime, the Node installation and the plugin roots are allowed
/// again. Writes are limited to the inherited standard streams, and no network
/// rule is present, so sockets are denied by the default policy.
pub fn seatbelt_profile(
    node: &Path,
    runtime: &Path,
    read_roots: &[PathBuf],
    home: Option<&Path>,
) -> String {
    let node_real = escape_path(node);
    let mut allowed = Vec::new();
    if let Some(parent) = node.parent() {
        allowed.push(parent.to_path_buf());
        if let Some(install) = parent.parent() {
            allowed.push(install.to_path_buf());
        }
    }
    if let Some(parent) = runtime.parent() {
        allowed.push(parent.to_path_buf());
    }
    allowed.extend(read_roots.iter().cloned());
    let mut unique: Vec<String> = allowed
        .iter()
        .map(|path| escape_path(path))
        .filter(|path| !path.is_empty() && path != "/")
        .collect();
    unique.sort();
    unique.dedup();

    let mut denied = vec![
        "/Users".to_string(),
        "/Volumes".to_string(),
        "/private/tmp".to_string(),
        "/private/var/folders".to_string(),
    ];
    if let Some(home) = home {
        let home = escape_path(home);
        if !home.is_empty() && home != "/" {
            denied.push(home);
        }
    }
    denied.sort();
    denied.dedup();

    let denied_rules = denied
        .iter()
        .map(|path| format!("(subpath \"{path}\")"))
        .collect::<Vec<_>>()
        .join(" ");
    let allowed_rules = unique
        .iter()
        .map(|path| format!("(subpath \"{path}\")"))
        .collect::<Vec<_>>()
        .join(" ");

    format!(
        "(version 1)\n\
         (deny default)\n\
         (allow process-exec (literal \"{node_real}\"))\n\
         (allow process-fork)\n\
         (allow signal (target self))\n\
         (allow sysctl-read)\n\
         (allow mach-lookup)\n\
         (allow file-read*)\n\
         (deny file-read-data {denied_rules})\n\
         (allow file-read* file-read-data {allowed_rules})\n\
         (allow file-write* (literal \"/dev/null\") (literal \"/dev/stdout\") (literal \"/dev/stderr\"))\n"
    )
}

fn escape_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    fn node_binary() -> Option<PathBuf> {
        let candidate = Command::new("which").arg("node").output().ok()?;
        if !candidate.status.success() {
            return None;
        }
        let path = PathBuf::from(String::from_utf8_lossy(&candidate.stdout).trim());
        path.is_file().then_some(path)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn seatbelt_profile_denies_network_writes_and_user_data_by_default() {
        let profile = seatbelt_profile(
            Path::new("/opt/homebrew/bin/node"),
            Path::new("/Applications/Flickdash/runtime.cjs"),
            &[
                PathBuf::from("/Users/synthetic/Library/Application Support/Flickdash/plugins"),
                PathBuf::from("/Users/synthetic/dev/plugin"),
            ],
            Some(Path::new("/Users/synthetic")),
        );
        assert!(profile.contains("(deny default)"));
        assert!(profile.contains("(deny file-read-data"));
        assert!(profile.contains("/Users/synthetic"));
        assert!(profile.contains("/Applications/Flickdash"));
        assert!(profile.contains("(allow file-write* (literal \"/dev/null\")"));
        assert!(!profile.contains("(allow network"));
    }

    #[test]
    fn sandbox_can_only_be_disabled_explicitly() {
        assert!(sandbox_enabled(None));
        assert!(sandbox_enabled(Some("on")));
        assert!(!sandbox_enabled(Some("off")));
        assert!(!sandbox_enabled(Some("0")));
        assert!(!sandbox_enabled(Some("false")));
        assert!(!sandbox_enabled(Some("none")));
    }

    #[test]
    fn windows_runtime_job_limits_allow_one_process_and_cap_memory() {
        let limits = runtime_job_limits();
        assert_eq!(limits.active_process_limit, 1);
        assert!(limits.memory_limit_bytes >= 256 * 1024 * 1024);
        assert!(limits.memory_limit_bytes <= 4 * 1024 * 1024 * 1024);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_job_containment_tracks_and_terminates_the_child() {
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        let mut child = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn synthetic child");
        let containment = crate::windows_sandbox::adopt(&child).expect("job containment");
        assert!(containment.contains(&child), "child must be a job member");
        assert!(child.try_wait().expect("poll").is_none());
        drop(containment);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut exited = false;
        while Instant::now() < deadline {
            if child.try_wait().expect("poll").is_some() {
                exited = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !exited {
            let _ = child.kill();
        }
        let _ = child.wait();
        assert!(
            exited,
            "closing the last job handle must terminate the child"
        );
    }

    #[test]
    fn node_permission_model_flag_matches_the_runtime_version() {
        assert_eq!(
            permission_flag(Some((20, 0))),
            Some("--experimental-permission")
        );
        assert_eq!(
            permission_flag(Some((22, 12))),
            Some("--experimental-permission")
        );
        assert_eq!(permission_flag(Some((22, 13))), Some("--permission"));
        assert_eq!(
            permission_flag(Some((23, 4))),
            Some("--experimental-permission")
        );
        assert_eq!(permission_flag(Some((23, 5))), Some("--permission"));
        assert_eq!(permission_flag(Some((24, 0))), Some("--permission"));
        assert_eq!(permission_flag(Some((18, 19))), None);
        assert_eq!(parse_node_version("v24.14.1"), Some((24, 14)));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn seatbelt_child_can_read_plugin_files_but_cannot_write_or_reach_home() {
        let Some(node) = node_binary() else {
            return;
        };
        let sandbox = PathBuf::from("/usr/bin/sandbox-exec");
        if !sandbox.is_file() {
            return;
        }
        let directory = tempfile::tempdir().expect("temp dir");
        let plugin_root = directory.path().join("plugin");
        std::fs::create_dir_all(&plugin_root).expect("plugin root");
        let plugin_root = std::fs::canonicalize(&plugin_root).unwrap_or(plugin_root);
        std::fs::write(plugin_root.join("sample.txt"), "synthetic").expect("fixture");
        let outside_file = directory.path().join("outside.txt");
        std::fs::write(&outside_file, "outside").expect("outside fixture");
        let runtime = directory.path().join("runtime.cjs");
        std::fs::write(&runtime, "// synthetic runtime").expect("runtime");
        let profile = seatbelt_profile(
            &std::fs::canonicalize(&node).unwrap_or(node.clone()),
            &std::fs::canonicalize(&runtime).unwrap_or(runtime.clone()),
            std::slice::from_ref(&plugin_root),
            std::env::var_os("HOME").map(PathBuf::from).as_deref(),
        );
        let permission = node_permission_args(&node, &runtime, std::slice::from_ref(&plugin_root));
        let has_permission_model = !permission.is_empty();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listener");
        let port = listener.local_addr().expect("address").port();
        let probe = plugin_root.join("probe.cjs");
        std::fs::write(
            &probe,
            r#"const fs = require("node:fs");
const net = require("node:net");
const cp = require("node:child_process");
const { Worker } = require("node:worker_threads");
const [allowed, write, outside, home, node, port] = process.argv.slice(2);
(async () => {
  const read = fs.readFileSync(allowed, "utf8");
  let writeDenied = false;
  try { fs.writeFileSync(write, "x"); } catch { writeDenied = true; }
  let outsideDenied = false;
  try { fs.readFileSync(outside, "utf8"); } catch { outsideDenied = true; }
  let homeDenied = true;
  if (home) {
    try { fs.readdirSync(home); homeDenied = false; } catch {}
  }
  let childDenied = true;
  try { cp.execFileSync(node, ["--version"]); childDenied = false; } catch {}
  let workerDenied = true;
  try { new Worker("", { eval: true }); workerDenied = false; } catch {}
  const networkDenied = await new Promise((resolve) => {
    const socket = net.connect({ port: Number(port), host: "127.0.0.1" });
    const done = (value) => { socket.destroy(); resolve(value); };
    socket.once("connect", () => done(false));
    socket.once("error", () => done(true));
    const timer = setTimeout(() => done(true), 300);
    timer.unref?.();
  });
  console.log(JSON.stringify({ read, writeDenied, outsideDenied, homeDenied, childDenied, workerDenied, networkDenied }));
})();
"#,
        )
        .expect("probe");
        let mut command = Command::new(sandbox);
        command
            .arg("-p")
            .arg(&profile)
            .arg(&node)
            .args(&permission)
            .arg(&probe)
            .arg(plugin_root.join("sample.txt"))
            .arg(plugin_root.join("escape.txt"))
            .arg(&outside_file)
            .arg(std::env::var_os("HOME").unwrap_or_default())
            .arg(&node)
            .arg(port.to_string())
            .env_clear();
        let output = command.output().expect("sandbox probe");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(text.contains("\"read\":\"synthetic\""), "{text}");
        assert!(text.contains("\"writeDenied\":true"), "{text}");
        assert!(text.contains("\"outsideDenied\":true"), "{text}");
        assert!(text.contains("\"homeDenied\":true"), "{text}");
        if has_permission_model {
            assert!(text.contains("\"childDenied\":true"), "{text}");
            assert!(text.contains("\"workerDenied\":true"), "{text}");
        }
        assert!(text.contains("\"networkDenied\":true"), "{text}");
        assert!(!plugin_root.join("escape.txt").exists());
        drop(listener);
    }
}
