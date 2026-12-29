#[cfg(target_os = "windows")]
use std::io::Read;
#[cfg(target_os = "windows")]
use std::path::Path;
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use std::process::{Command, Stdio};
#[cfg(target_os = "windows")]
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use crate::PlatformError;
#[cfg(not(target_os = "windows"))]
use crate::PlatformError;

pub const POWERTOYS_DOWNLOAD_URL: &str = "https://learn.microsoft.com/windows/powertoys/install";
#[cfg(target_os = "windows")]
const SETTINGS_CLI: &str = "PowerToys.Settings.CLI.exe";
#[cfg(target_os = "windows")]
const LIGHT_SWITCH_CLI: &str = "PowerToys.LightSwitch.CLI.exe";
#[cfg(target_os = "windows")]
const AWAKE_CLI: &str = "PowerToys.Awake.exe";
#[cfg(target_os = "windows")]
const MAX_OUTPUT_BYTES: u64 = 512 * 1024;
#[cfg(target_os = "windows")]
const COMMAND_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerToysStatus {
    pub supported: bool,
    pub installed: bool,
    pub install_dir: Option<String>,
    pub has_settings_cli: bool,
    pub has_light_switch_cli: bool,
    pub has_awake_cli: bool,
    pub download_url: String,
}

pub fn is_safe_module_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
}

pub fn is_safe_light_switch_mode(mode: &str) -> bool {
    matches!(
        mode,
        "Off" | "FixedHours" | "SunsetToSunrise" | "FollowNightLight"
    )
}

pub fn candidate_cli_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local).join("PowerToys");
        dirs.push(base.join("bin"));
        dirs.push(base);
    }
    if let Some(program_files) = std::env::var_os("ProgramFiles") {
        let base = PathBuf::from(program_files).join("PowerToys");
        dirs.push(base.join("bin"));
        dirs.push(base);
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for entry in std::env::split_paths(&path_var) {
            if !entry.as_os_str().is_empty() {
                dirs.push(entry);
            }
        }
    }
    dirs
}

#[cfg(not(target_os = "windows"))]
const SETTINGS_CLI: &str = "PowerToys.Settings.CLI.exe";
#[cfg(not(target_os = "windows"))]
const LIGHT_SWITCH_CLI: &str = "PowerToys.LightSwitch.CLI.exe";
#[cfg(not(target_os = "windows"))]
const AWAKE_CLI: &str = "PowerToys.Awake.exe";

fn find_cli_in_dirs(dirs: &[PathBuf], binary: &str) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(binary))
        .find(|candidate| candidate.is_file())
}

fn detect_in_dirs(dirs: &[PathBuf], supported: bool) -> PowerToysStatus {
    if !supported {
        return PowerToysStatus {
            supported: false,
            installed: false,
            install_dir: None,
            has_settings_cli: false,
            has_light_switch_cli: false,
            has_awake_cli: false,
            download_url: POWERTOYS_DOWNLOAD_URL.to_string(),
        };
    }
    let settings_cli = find_cli_in_dirs(dirs, SETTINGS_CLI);
    let light_switch_cli = find_cli_in_dirs(dirs, LIGHT_SWITCH_CLI);
    let awake_cli = find_cli_in_dirs(dirs, AWAKE_CLI);
    let install_dir = settings_cli
        .as_ref()
        .or(light_switch_cli.as_ref())
        .or(awake_cli.as_ref())
        .and_then(|path| path.parent())
        .map(|dir| dir.to_string_lossy().to_string());
    let installed = settings_cli.is_some() || light_switch_cli.is_some() || awake_cli.is_some();
    PowerToysStatus {
        supported: true,
        installed,
        install_dir,
        has_settings_cli: settings_cli.is_some(),
        has_light_switch_cli: light_switch_cli.is_some(),
        has_awake_cli: awake_cli.is_some(),
        download_url: POWERTOYS_DOWNLOAD_URL.to_string(),
    }
}

#[cfg(target_os = "windows")]
fn run_cli(bin: &Path, args: &[&str], timeout: Duration) -> Result<String, PlatformError> {
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let start = Instant::now();
    loop {
        match child.try_wait()? {
            Some(status) => {
                let mut stdout_buf = String::new();
                if let Some(stdout) = child.stdout.take() {
                    stdout
                        .take(MAX_OUTPUT_BYTES)
                        .read_to_string(&mut stdout_buf)?;
                }
                if status.success() {
                    return Ok(stdout_buf);
                }
                let mut stderr_buf = String::new();
                if let Some(stderr) = child.stderr.take() {
                    let _ = stderr.take(4096).read_to_string(&mut stderr_buf);
                }
                let detail = stderr_buf.trim();
                return Err(PlatformError::LaunchFailed(if detail.is_empty() {
                    format!("powertoys cli exit {:?}", status.code())
                } else {
                    detail.to_string()
                }));
            }
            None => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(PlatformError::LaunchFailed("powertoys timeout".to_string()));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn resolve_cli(binary: &str) -> Result<PathBuf, PlatformError> {
    find_cli_in_dirs(&candidate_cli_dirs(), binary)
        .ok_or_else(|| PlatformError::Unsupported(format!("powertoys_cli:{binary}")))
}

pub fn detect() -> PowerToysStatus {
    let supported = cfg!(target_os = "windows");
    let dirs = if supported {
        candidate_cli_dirs()
    } else {
        Vec::new()
    };
    detect_in_dirs(&dirs, supported)
}

pub fn list_modules_json() -> Result<String, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        let cli = resolve_cli(SETTINGS_CLI)?;
        run_cli(&cli, &["--list-modules", "--json"], COMMAND_TIMEOUT)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(PlatformError::Unsupported("powertoys".to_string()))
    }
}

pub fn set_module_enabled(module_id: &str, enabled: bool) -> Result<(), PlatformError> {
    if !is_safe_module_id(module_id) {
        return Err(PlatformError::LaunchFailed("invalid module id".to_string()));
    }
    #[cfg(target_os = "windows")]
    {
        let cli = resolve_cli(SETTINGS_CLI)?;
        let flag = if enabled { "true" } else { "false" };
        let _ = run_cli(
            &cli,
            &["--set-module", module_id, "--enabled", flag],
            COMMAND_TIMEOUT,
        )?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enabled;
        Err(PlatformError::Unsupported("powertoys".to_string()))
    }
}

pub fn light_switch_status_json() -> Result<String, PlatformError> {
    #[cfg(target_os = "windows")]
    {
        let cli = resolve_cli(LIGHT_SWITCH_CLI)?;
        run_cli(&cli, &["status", "--json"], COMMAND_TIMEOUT)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(PlatformError::Unsupported("powertoys".to_string()))
    }
}

pub fn light_switch_toggle() -> Result<(), PlatformError> {
    #[cfg(target_os = "windows")]
    {
        let cli = resolve_cli(LIGHT_SWITCH_CLI)?;
        let _ = run_cli(&cli, &["toggle"], COMMAND_TIMEOUT)?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err(PlatformError::Unsupported("powertoys".to_string()))
    }
}

pub fn light_switch_set_mode(mode: &str) -> Result<(), PlatformError> {
    if !is_safe_light_switch_mode(mode) {
        return Err(PlatformError::LaunchFailed(
            "invalid light switch mode".to_string(),
        ));
    }
    #[cfg(target_os = "windows")]
    {
        let cli = resolve_cli(LIGHT_SWITCH_CLI)?;
        let _ = run_cli(&cli, &["set-mode", mode], COMMAND_TIMEOUT)?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = mode;
        Err(PlatformError::Unsupported("powertoys".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_module_ids_and_modes() {
        assert!(is_safe_module_id("LightSwitch"));
        assert!(is_safe_module_id("FancyZones"));
        assert!(is_safe_module_id("Color-Picker_2"));
        assert!(!is_safe_module_id(""));
        assert!(!is_safe_module_id("bad module"));
        assert!(!is_safe_module_id("../evil"));
        assert!(!is_safe_module_id("LightSwitch;calc"));

        assert!(is_safe_light_switch_mode("Off"));
        assert!(is_safe_light_switch_mode("FixedHours"));
        assert!(is_safe_light_switch_mode("SunsetToSunrise"));
        assert!(is_safe_light_switch_mode("FollowNightLight"));
        assert!(!is_safe_light_switch_mode("Custom"));
        assert!(!is_safe_light_switch_mode(""));
    }

    #[test]
    fn detects_unsupported_and_empty_dirs_cleanly() {
        let unsupported = detect_in_dirs(&[], false);
        assert!(!unsupported.supported);
        assert!(!unsupported.installed);
        assert_eq!(unsupported.download_url, POWERTOYS_DOWNLOAD_URL);

        let missing = detect_in_dirs(&[PathBuf::from("/nonexistent-flickdash-powertoys")], true);
        assert!(missing.supported);
        assert!(!missing.installed);
        assert!(missing.install_dir.is_none());
    }
}
