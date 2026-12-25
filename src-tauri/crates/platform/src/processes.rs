//! Cross-platform process listing and termination.
//!
//! Parsing helpers are pure Rust so both macOS `ps` and Windows `tasklist`
//! outputs are unit-tested on every platform. All commands pass fixed binary
//! paths and argument arrays (never shell interpolation) and refuse to kill
//! PID 0 or the launcher's own process.

use crate::PlatformError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: String,
    pub memory: String,
    pub memory_kb: u64,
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
        let comm_start = trimmed
            .find(rss_str)
            .and_then(|pos| trimmed[pos + rss_str.len()..].find(|c: char| !c.is_whitespace()).map(|off| pos + rss_str.len() + off));
        let raw_name = comm_start.map(|idx| &trimmed[idx..]).unwrap_or("");
        let name = basename_of(raw_name);
        if name.is_empty() {
            continue;
        }
        rows.push(ProcessEntry {
            pid,
            name,
            cpu_percent: format!("{cpu_str}%"),
            memory: format_kb(rss_kb),
            memory_kb: rss_kb,
        });
    }
    rows.sort_by(|a, b| b.memory_kb.cmp(&a.memory_kb).then_with(|| a.name.cmp(&b.name)));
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
            memory: format_kb(memory_kb),
            memory_kb,
        });
    }
    rows.sort_by(|a, b| b.memory_kb.cmp(&a.memory_kb).then_with(|| a.name.cmp(&b.name)));
    rows
}

/// Lists running processes sorted by memory usage (descending).
pub fn list_processes() -> Result<Vec<ProcessEntry>, PlatformError> {
    list_processes_impl()
}

/// Terminates a running process by PID (`force = true` sends SIGKILL / `/F`).
pub fn kill_process(pid: u32, force: bool) -> Result<(), PlatformError> {
    if pid == 0 || pid == std::process::id() {
        return Err(PlatformError::OpenFailed(format!("refused pid {pid}")));
    }
    kill_process_impl(pid, force)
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
    Ok(parse_ps_output(&stdout, std::process::id()))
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
    Ok(parse_tasklist_csv(&stdout, std::process::id()))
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
        assert_eq!(rows[0].memory, "512 MB");
        assert_eq!(rows[1].pid, 456);
        assert_eq!(rows[1].memory, "64 MB");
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
        assert_eq!(rows[1].pid, 2345);
        assert_eq!(rows[1].memory, "12 MB");
    }

    #[test]
    fn refuses_to_kill_pid_zero_or_self() {
        assert!(kill_process(0, false).is_err());
        assert!(kill_process(std::process::id(), true).is_err());
    }
}
