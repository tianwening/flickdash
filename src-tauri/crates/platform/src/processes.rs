//! Cross-platform process listing and termination.
//!
//! Parsing helpers are pure Rust so both macOS `ps` and Windows `tasklist`
//! outputs are unit-tested on every platform. All commands pass fixed binary
//! paths and argument arrays (never shell interpolation) and refuse to kill
//! PID 0 or the launcher's own process.

use crate::PlatformError;

#[derive(Debug, Clone, PartialEq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: String,
    pub cpu_value: f64,
    pub memory: String,
    pub memory_kb: u64,
    /// Platform-specific process creation identity, used to reject PID reuse.
    pub start_time: Option<u64>,
    /// Application bundle or executable path used to look up the process icon.
    pub icon_path: Option<String>,
}

/// The outermost `.app` bundle that owns an executable path.
///
/// Helpers live inside nested bundles such as
/// `/Applications/Google Chrome.app/.../Google Chrome Helper.app/...`, but the
/// icon users recognize belongs to the outer application bundle.
pub fn app_bundle_path(executable: &str) -> Option<String> {
    let trimmed = executable.trim();
    let index = trimmed.find(".app/")?;
    Some(trimmed[..index + ".app".len()].to_string())
}

fn format_kb(kb: u64) -> String {
    if kb >= 1024 * 1024 {
        format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
    } else if kb >= 1024 {
        format!("{:.0} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    }
}

fn basename_of(raw: &str) -> String {
    let trimmed = raw.trim();
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .filter(|part| !part.is_empty())
        .unwrap_or(trimmed)
        .to_string()
}

/// Parses `ps -axo pid=,pcpu=,rss=,comm=` output (macOS / Unix).
pub fn parse_ps_output(output: &str, own_pid: u32) -> Vec<ProcessEntry> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let (Some(pid_str), Some(cpu_str), Some(rss_str)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if pid == 0 || pid == own_pid {
            continue;
        }
        let rss_kb = rss_str.parse::<u64>().unwrap_or(0);
        let comm_start = trimmed.find(rss_str).and_then(|pos| {
            trimmed[pos + rss_str.len()..]
                .find(|c: char| !c.is_whitespace())
                .map(|off| pos + rss_str.len() + off)
        });
        let raw_name = comm_start.map(|idx| &trimmed[idx..]).unwrap_or("");
        let name = basename_of(raw_name);
        if name.is_empty() {
            continue;
        }
        rows.push(ProcessEntry {
            pid,
            name,
            cpu_percent: format!("{cpu_str}%"),
            cpu_value: cpu_str.parse::<f64>().unwrap_or(0.0),
            memory: format_kb(rss_kb),
            memory_kb: rss_kb,
            start_time: None,
            icon_path: app_bundle_path(raw_name),
        });
    }
    rows.sort_by(|a, b| {
        b.memory_kb
            .cmp(&a.memory_kb)
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

/// Parses a single CSV line produced by `tasklist.exe /FO CSV /NH`.
fn parse_csv_fields(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                current.push('"');
                chars.next();
            }
            '"' => {
                in_quotes = !in_quotes;
            }
            ',' if !in_quotes => {
                fields.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    fields.push(current);
    fields
}

/// Parses `tasklist.exe /FO CSV /NH` output (Windows).
pub fn parse_tasklist_csv(output: &str, own_pid: u32) -> Vec<ProcessEntry> {
    let mut rows = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let fields = parse_csv_fields(trimmed);
        if fields.len() < 5 {
            continue;
        }
        let name = basename_of(&fields[0]);
        let Ok(pid) = fields[1].trim().parse::<u32>() else {
            continue;
        };
        if pid == 0 || pid == own_pid || name.is_empty() {
            continue;
        }
        let mem_digits: String = fields[4].chars().filter(|c| c.is_ascii_digit()).collect();
        let memory_kb = mem_digits.parse::<u64>().unwrap_or(0);
        rows.push(ProcessEntry {
            pid,
            name,
            cpu_percent: String::new(),
            cpu_value: 0.0,
            memory: format_kb(memory_kb),
            memory_kb,
            start_time: None,
            icon_path: None,
        });
    }
    rows.sort_by(|a, b| {
        b.memory_kb
            .cmp(&a.memory_kb)
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

/// Lists running processes sorted by memory usage (descending).
pub fn list_processes() -> Result<Vec<ProcessEntry>, PlatformError> {
    list_processes_impl()
}

/// Terminates a running process by PID (`force = true` sends SIGKILL / `/F`).
pub fn kill_process(pid: u32, force: bool) -> Result<(), PlatformError> {
    kill_process_checked(pid, force, None)
}

/// Terminates a process only when its platform creation identity still matches.
pub fn kill_process_checked(
    pid: u32,
    force: bool,
    expected_start_time: Option<u64>,
) -> Result<(), PlatformError> {
    if pid == 0 || pid == std::process::id() {
        return Err(PlatformError::OpenFailed(format!("refused pid {pid}")));
    }
    if let Some(expected) = expected_start_time {
        let current = process_start_time(pid)
            .ok_or_else(|| PlatformError::ApplicationNotRunning(format!("pid {pid}")))?;
        if current != expected {
            return Err(PlatformError::ApplicationNotRunning(format!("pid {pid}")));
        }
    }
    kill_process_impl(pid, force)
}

#[cfg(any(target_os = "windows", test))]
fn windows_cpu_percent(creation: u64, kernel: u64, user: u64, now: u64, logical_cpus: u32) -> f64 {
    let elapsed = now.saturating_sub(creation);
    let used = kernel.saturating_add(user);
    if creation == 0 || elapsed == 0 || used == 0 {
        return 0.0;
    }
    let maximum = f64::from(logical_cpus.max(1)) * 100.0;
    ((used as f64 / elapsed as f64) * 100.0).clamp(0.0, maximum)
}

#[cfg(target_os = "macos")]
fn process_start_time(pid: u32) -> Option<u64> {
    let pid = i32::try_from(pid).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if bytes != size {
        return None;
    }
    let info = unsafe { info.assume_init() };
    info.pbi_start_tvsec
        .checked_mul(1_000_000)?
        .checked_add(info.pbi_start_tvusec)
}

#[cfg(target_os = "windows")]
fn windows_filetime_now() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};

    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    (elapsed
        .as_secs()
        .saturating_add(11_644_473_600)
        .saturating_mul(10_000_000))
    .saturating_add(u64::from(elapsed.subsec_nanos() / 100))
}

#[cfg(target_os = "windows")]
fn windows_process_times(pid: u32) -> Option<(u64, u64, u64)> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut times = [FILETIME::default(); 4];
    let base = times.as_mut_ptr();
    let read = unsafe { GetProcessTimes(handle, base, base.add(1), base.add(2), base.add(3)) };
    let _ = unsafe { CloseHandle(handle) };
    read.ok()?;
    let value =
        |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some((value(&times[0]), value(&times[1]), value(&times[2])))
}

#[cfg(target_os = "windows")]
fn process_start_time(pid: u32) -> Option<u64> {
    windows_process_times(pid).map(|(creation, _, _)| creation)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn process_start_time(_pid: u32) -> Option<u64> {
    None
}

#[cfg(target_os = "macos")]
fn list_processes_impl() -> Result<Vec<ProcessEntry>, PlatformError> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-axo", "pid=,pcpu=,rss=,comm="])
        .output()?;
    if !output.status.success() {
        return Err(PlatformError::LaunchFailed("ps".to_string()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut rows = parse_ps_output(&stdout, std::process::id());
    for row in &mut rows {
        row.start_time = process_start_time(row.pid);
    }
    Ok(rows)
}

#[cfg(target_os = "macos")]
fn kill_process_impl(pid: u32, force: bool) -> Result<(), PlatformError> {
    let signal = if force { "-KILL" } else { "-TERM" };
    let status = std::process::Command::new("/bin/kill")
        .args([signal, &pid.to_string()])
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(format!("kill {pid}")))
    }
}

#[cfg(target_os = "windows")]
fn list_processes_impl() -> Result<Vec<ProcessEntry>, PlatformError> {
    let output = std::process::Command::new("tasklist.exe")
        .args(["/FO", "CSV", "/NH"])
        .output()?;
    if !output.status.success() {
        return Err(PlatformError::LaunchFailed("tasklist".to_string()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut rows = parse_tasklist_csv(&stdout, std::process::id());
    let now = windows_filetime_now();
    let logical_cpus = std::thread::available_parallelism()
        .map(|count| count.get() as u32)
        .unwrap_or(1);
    for row in &mut rows {
        row.icon_path = crate::windows::process_image_path(row.pid);
        if let Some((creation, kernel, user)) = windows_process_times(row.pid) {
            let cpu = windows_cpu_percent(creation, kernel, user, now, logical_cpus);
            row.cpu_value = (cpu * 10.0).round() / 10.0;
            row.cpu_percent = format!("{:.1}%", row.cpu_value);
            row.start_time = (creation > 0).then_some(creation);
        }
    }
    Ok(rows)
}

#[cfg(target_os = "windows")]
fn kill_process_impl(pid: u32, force: bool) -> Result<(), PlatformError> {
    let mut cmd = std::process::Command::new("taskkill.exe");
    cmd.args(["/PID", &pid.to_string()]);
    if force {
        cmd.arg("/F");
    }
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(format!("taskkill {pid}")))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn list_processes_impl() -> Result<Vec<ProcessEntry>, PlatformError> {
    Err(PlatformError::Unsupported("process.list".to_string()))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn kill_process_impl(_pid: u32, _force: bool) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("process.kill".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ps_output_sorts_by_memory_and_skips_own_pid() {
        let sample = "\
  123  12.4  524288 /Applications/Google Chrome.app/Contents/MacOS/Google Chrome
  456   0.5   65536 /usr/sbin/syslogd
  999   1.2  102400 /Users/me/flickdash
    0   0.0       0 kernel_task
";
        let rows = parse_ps_output(sample, 999);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].pid, 123);
        assert_eq!(rows[0].name, "Google Chrome");
        assert_eq!(rows[0].cpu_percent, "12.4%");
        assert_eq!(rows[0].cpu_value, 12.4);
        assert_eq!(rows[0].memory, "512 MB");
        assert_eq!(
            rows[0].icon_path.as_deref(),
            Some("/Applications/Google Chrome.app")
        );
        assert_eq!(rows[0].start_time, None);
        assert_eq!(rows[1].pid, 456);
        assert_eq!(rows[1].memory, "64 MB");
        assert_eq!(rows[1].icon_path, None);
    }

    #[test]
    fn resolves_the_outermost_application_bundle() {
        assert_eq!(
            app_bundle_path(
                "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper (Renderer).app/Contents/MacOS/Google Chrome Helper (Renderer)"
            )
            .as_deref(),
            Some("/Applications/Google Chrome.app")
        );
        assert_eq!(app_bundle_path("/usr/sbin/syslogd"), None);
        assert_eq!(
            app_bundle_path("  /Applications/Demo.app/Contents/MacOS/Demo ").as_deref(),
            Some("/Applications/Demo.app")
        );
    }

    #[test]
    fn parses_windows_tasklist_csv_and_skips_own_pid() {
        let sample = "\
\"chrome.exe\",\"1234\",\"Console\",\"1\",\"412,672 K\"
\"flickdash.exe\",\"5555\",\"Console\",\"1\",\"80,000 K\"
\"notepad.exe\",\"2345\",\"Console\",\"1\",\"12,288 K\"
";
        let rows = parse_tasklist_csv(sample, 5555);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].pid, 1234);
        assert_eq!(rows[0].name, "chrome.exe");
        assert_eq!(rows[0].memory, "403 MB");
        assert_eq!(rows[0].cpu_value, 0.0);
        assert_eq!(rows[0].start_time, None);
        assert_eq!(rows[0].icon_path, None);
        assert_eq!(rows[1].pid, 2345);
        assert_eq!(rows[1].memory, "12 MB");
    }

    #[test]
    fn refuses_to_kill_pid_zero_or_self() {
        assert!(kill_process(0, false).is_err());
        assert!(kill_process(std::process::id(), true).is_err());
    }

    #[test]
    fn windows_cpu_usage_is_bounded_percent_of_elapsed_time() {
        assert_eq!(windows_cpu_percent(100, 0, 0, 200, 4), 0.0);
        assert!((windows_cpu_percent(100, 30, 20, 300, 4) - 25.0).abs() < f64::EPSILON);
        assert_eq!(windows_cpu_percent(100, 500, 500, 300, 4), 400.0);
        assert_eq!(windows_cpu_percent(300, 50, 50, 300, 4), 0.0);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn process_identity_is_stable_for_the_current_process() {
        let pid = std::process::id();
        let first = process_start_time(pid).expect("macOS process start time");
        let second = process_start_time(pid).expect("macOS process start time");
        assert_eq!(first, second);
    }
}
