//! The package managers of the machine.
//!
//! Every command is run with a fixed program and a fixed argument list, and
//! every command is bounded by a timeout, because a package manager that
//! waits for an answer must not freeze the panel.
//!
//! Upgrades can run in the background with streaming output (and cancellation),
//! falling back to a terminal window when a package asks for interactive input
//! or when the user explicitly requests a terminal.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use flickdash_packages::{
    package_id_is_safe, parse_brew_cleanup, parse_brew_missing, parse_brew_outdated,
    parse_choco_outdated, parse_scoop_status, parse_winget_upgrades, PackageKind, PackageRow,
    PackageState, Provider,
};

use crate::PlatformError;

/// How long a version check may take.
const DETECT_TIMEOUT: Duration = Duration::from_secs(8);
/// How long the listing of a package manager may take.
const COLLECT_TIMEOUT: Duration = Duration::from_secs(60);
/// How long the dry run of a cleanup may take.
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a background package action may take before timing out.
const RUN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// Maximum number of trailing output lines kept for diagnostics.
const MAX_TAIL_LINES: usize = 40;

/// Outcome of a background streaming package action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageRunOutcome {
    pub success: bool,
    pub cancelled: bool,
    pub needs_terminal: bool,
    pub exit_code: Option<i32>,
    pub tail_lines: Vec<String>,
}

/// What one provider has to say about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderStatus {
    pub provider: Provider,
    /// Whether the command of the provider was found.
    pub installed: bool,
    /// The version of the provider, empty when it does not print one.
    pub version: String,
}

/// What one provider has to say about its packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderSnapshot {
    pub provider: Provider,
    /// The packages that can be upgraded and the ones that are broken.
    pub rows: Vec<PackageRow>,
    /// The space a cleanup would free, zero when the provider has none.
    pub cleanup_bytes: u64,
}

/// A change the user asked for, which is carried out in a terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageAction {
    /// Upgrade one package.
    Upgrade {
        id: String,
        kind: PackageKind,
        state: PackageState,
    },
    /// Upgrade everything the provider knows.
    UpgradeAll,
    /// The health check of the provider.
    Diagnostics,
}

/// The output of a command of a package manager.
struct CommandOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

/// Runs a command and reads its output, giving up after `timeout`.
fn run_with_timeout(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<CommandOutput, PlatformError> {
    run_with_timeout_env(program, args, &[], timeout)
}

/// Runs a command with extra environment variables, giving up after `timeout`.
fn run_with_timeout_env(
    program: &str,
    args: &[&str],
    envs: &[(&str, &str)],
    timeout: Duration,
) -> Result<CommandOutput, PlatformError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in envs {
        command.env(key, value);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let mut err = String::new();
        if let Some(mut handle) = stdout {
            let mut buffer = Vec::new();
            let _ = handle.read_to_end(&mut buffer);
            out = String::from_utf8_lossy(&buffer).to_string();
        }
        if let Some(mut handle) = stderr {
            let mut buffer = Vec::new();
            let _ = handle.read_to_end(&mut buffer);
            err = String::from_utf8_lossy(&buffer).to_string();
        }
        (out, err)
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return Err(PlatformError::LaunchFailed(format!("{program} timed out")));
                }
                std::thread::sleep(Duration::from_millis(40));
            }
            Err(error) => return Err(PlatformError::Io(error)),
        }
    };
    let (stdout, stderr) = reader.join().unwrap_or_default();
    Ok(CommandOutput {
        success: status.success(),
        stdout,
        stderr,
    })
}

/// Looks a program up in the directories of the path.
fn find_in_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let mut candidates = vec![program.to_string()];
    if cfg!(target_os = "windows") {
        let extensions =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        for extension in extensions.split(';').filter(|value| !value.is_empty()) {
            candidates.push(format!("{program}{extension}"));
        }
    }
    for directory in std::env::split_paths(&path) {
        for candidate in &candidates {
            let full = directory.join(candidate);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// The names a provider may have on this machine.
fn program_names(provider: Provider) -> &'static [&'static str] {
    match provider {
        Provider::Brew => &["brew"],
        Provider::Winget => &["winget", "winget.exe"],
        Provider::Scoop => &["scoop", "scoop.cmd", "scoop.ps1"],
        Provider::Choco => &["choco", "choco.exe"],
    }
}

/// The command that prints the version of a provider.
fn version_command(provider: Provider) -> Option<(&'static str, &'static [&'static str])> {
    match provider {
        Provider::Brew => Some(("brew", &["--version"])),
        Provider::Winget => Some(("winget", &["--version"])),
        Provider::Choco => Some(("choco", &["--version"])),
        // Scoop prints no version of its own.
        Provider::Scoop => None,
    }
}

/// The version out of what a provider printed.
fn version_of(output: &str) -> String {
    output
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .last()
        .unwrap_or_default()
        .trim_start_matches('v')
        .to_string()
}

/// Looks for every package manager of this platform.
pub fn detect_providers() -> Vec<ProviderStatus> {
    Provider::ALL
        .iter()
        .map(|provider| {
            let installed = program_names(*provider)
                .iter()
                .any(|name| find_in_path(name).is_some());
            let version = if installed {
                version_command(*provider)
                    .and_then(|(program, args)| {
                        run_with_timeout(program, args, DETECT_TIMEOUT).ok()
                    })
                    .filter(|output| output.success)
                    .map(|output| version_of(&output.stdout))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            ProviderStatus {
                provider: *provider,
                installed,
                version,
            }
        })
        .collect()
}

/// Reads the packages of one provider.
pub fn collect(provider: Provider) -> Result<ProviderSnapshot, PlatformError> {
    match provider {
        Provider::Brew => collect_brew(),
        Provider::Winget => collect_winget(),
        Provider::Scoop => collect_scoop(),
        Provider::Choco => collect_choco(),
    }
}

fn collect_brew() -> Result<ProviderSnapshot, PlatformError> {
    const BREW_ENV: &[(&str, &str)] = &[
        ("HOMEBREW_NO_AUTO_UPDATE", "1"),
        ("HOMEBREW_NO_ENV_HINTS", "1"),
    ];
    let (outdated, missing, cleanup) = std::thread::scope(|scope| {
        let outdated_handle = scope.spawn(|| {
            run_with_timeout_env(
                "brew",
                &["outdated", "--json=v2"],
                BREW_ENV,
                COLLECT_TIMEOUT,
            )
        });
        let missing_handle =
            scope.spawn(|| run_with_timeout_env("brew", &["missing"], BREW_ENV, COLLECT_TIMEOUT));
        let cleanup_handle = scope
            .spawn(|| run_with_timeout_env("brew", &["cleanup", "-n"], BREW_ENV, CLEANUP_TIMEOUT));
        (
            outdated_handle.join().unwrap_or_else(|_| {
                Err(PlatformError::LaunchFailed(
                    "brew outdated panicked".to_string(),
                ))
            }),
            missing_handle.join().unwrap_or_else(|_| {
                Err(PlatformError::LaunchFailed(
                    "brew missing panicked".to_string(),
                ))
            }),
            cleanup_handle.join().unwrap_or_else(|_| {
                Err(PlatformError::LaunchFailed(
                    "brew cleanup panicked".to_string(),
                ))
            }),
        )
    });
    let outdated = outdated?;
    let mut rows = parse_brew_outdated(&outdated.stdout);
    // `brew missing` exits with a failure when it found something, so its
    // output is read even though the command did not succeed.
    if let Ok(missing) = missing {
        rows.extend(parse_brew_missing(&missing.stdout));
    }
    let cleanup_bytes = cleanup
        .ok()
        .filter(|output| output.success)
        .map(|output| parse_brew_cleanup(&output.stdout))
        .unwrap_or(0);
    Ok(ProviderSnapshot {
        provider: Provider::Brew,
        rows,
        cleanup_bytes,
    })
}

fn collect_winget() -> Result<ProviderSnapshot, PlatformError> {
    let output = run_with_timeout(
        "winget",
        &[
            "list",
            "--upgrade-available",
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
        COLLECT_TIMEOUT,
    )?;
    let rows = parse_winget_upgrades(&output.stdout);
    Ok(ProviderSnapshot {
        provider: Provider::Winget,
        rows,
        cleanup_bytes: 0,
    })
}

fn collect_scoop() -> Result<ProviderSnapshot, PlatformError> {
    let output = run_with_timeout("scoop", &["status"], COLLECT_TIMEOUT)?;
    let rows = parse_scoop_status(&output.stdout);
    Ok(ProviderSnapshot {
        provider: Provider::Scoop,
        rows,
        cleanup_bytes: 0,
    })
}

fn collect_choco() -> Result<ProviderSnapshot, PlatformError> {
    let output = run_with_timeout(
        "choco",
        &["outdated", "--limit-output", "--ignore-unfound"],
        COLLECT_TIMEOUT,
    )?;
    let rows = parse_choco_outdated(&output.stdout);
    Ok(ProviderSnapshot {
        provider: Provider::Choco,
        rows,
        cleanup_bytes: 0,
    })
}

/// The command line that carries out an action of a provider.
pub fn provider_command(
    provider: Provider,
    action: &PackageAction,
) -> Result<String, PlatformError> {
    let id = match action {
        PackageAction::Upgrade { id, .. } => id,
        _ => "",
    };
    if !id.is_empty() && !package_id_is_safe(id) {
        return Err(PlatformError::OpenFailed(format!("unsafe package id {id}")));
    }
    Ok(match (provider, action) {
        (Provider::Brew, PackageAction::Upgrade { id, kind, state }) => match (kind, state) {
            (PackageKind::Cask, _) => format!("brew upgrade --cask {id}"),
            (_, PackageState::Broken) => format!("brew reinstall {id}"),
            _ => format!("brew upgrade {id}"),
        },
        (Provider::Brew, PackageAction::UpgradeAll) => "brew upgrade".to_string(),
        (Provider::Brew, PackageAction::Diagnostics) => "brew doctor".to_string(),
        (Provider::Winget, PackageAction::Upgrade { id, .. }) => format!(
            "winget upgrade --id {id} --accept-package-agreements --accept-source-agreements"
        ),
        (Provider::Winget, PackageAction::UpgradeAll) => {
            "winget upgrade --all --accept-package-agreements --accept-source-agreements"
                .to_string()
        }
        (Provider::Winget, PackageAction::Diagnostics) => "winget source update".to_string(),
        (Provider::Scoop, PackageAction::Upgrade { id, .. }) => format!("scoop update {id}"),
        (Provider::Scoop, PackageAction::UpgradeAll) => "scoop update *".to_string(),
        (Provider::Scoop, PackageAction::Diagnostics) => "scoop checkup".to_string(),
        (Provider::Choco, PackageAction::Upgrade { id, .. }) => format!("choco upgrade -y {id}"),
        (Provider::Choco, PackageAction::UpgradeAll) => "choco upgrade -y --all".to_string(),
        (Provider::Choco, PackageAction::Diagnostics) => {
            return Err(PlatformError::Unsupported("choco.diagnostics".to_string()));
        }
    })
}

/// Opens a terminal window and lets it run a command.
fn open_in_terminal(command: &str) -> Result<(), PlatformError> {
    open_in_terminal_impl(command)
}

#[cfg(target_os = "macos")]
fn open_in_terminal_impl(command: &str) -> Result<(), PlatformError> {
    let script =
        format!("tell application \"Terminal\"\nactivate\ndo script \"{command}\"\nend tell");
    let output = run_with_timeout("osascript", &["-e", &script], Duration::from_secs(20))?;
    if output.success {
        Ok(())
    } else {
        Err(PlatformError::OpenFailed(output.stderr.trim().to_string()))
    }
}

#[cfg(target_os = "windows")]
fn open_in_terminal_impl(command: &str) -> Result<(), PlatformError> {
    if find_in_path("wt.exe").is_some() {
        let output = run_with_timeout(
            "wt.exe",
            &["-w", "0", "new-tab", "cmd.exe", "/k", command],
            Duration::from_secs(20),
        )?;
        if output.success {
            return Ok(());
        }
    }
    let output = run_with_timeout(
        "cmd.exe",
        &["/c", "start", "", "cmd.exe", "/k", command],
        Duration::from_secs(20),
    )?;
    if output.success {
        Ok(())
    } else {
        Err(PlatformError::OpenFailed(output.stderr.trim().to_string()))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn open_in_terminal_impl(_command: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("packages.terminal".to_string()))
}

/// Builds a direct program + argument list without invoking a shell.
pub fn provider_program_and_args(
    provider: Provider,
    action: &PackageAction,
) -> Result<(&'static str, Vec<String>), PlatformError> {
    let id = match action {
        PackageAction::Upgrade { id, .. } => id,
        _ => "",
    };
    if !id.is_empty() && !package_id_is_safe(id) {
        return Err(PlatformError::OpenFailed(format!("unsafe package id {id}")));
    }
    let (program, args) = match (provider, action) {
        (Provider::Brew, PackageAction::Upgrade { id, kind, state }) => match (kind, state) {
            (PackageKind::Cask, _) => ("brew", vec!["upgrade", "--cask", id.as_str()]),
            (_, PackageState::Broken) => ("brew", vec!["reinstall", id.as_str()]),
            _ => ("brew", vec!["upgrade", id.as_str()]),
        },
        (Provider::Brew, PackageAction::UpgradeAll) => ("brew", vec!["upgrade"]),
        (Provider::Brew, PackageAction::Diagnostics) => ("brew", vec!["doctor"]),
        (Provider::Winget, PackageAction::Upgrade { id, .. }) => (
            "winget",
            vec![
                "upgrade",
                "--id",
                id.as_str(),
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
        ),
        (Provider::Winget, PackageAction::UpgradeAll) => (
            "winget",
            vec![
                "upgrade",
                "--all",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ],
        ),
        (Provider::Winget, PackageAction::Diagnostics) => ("winget", vec!["source", "update"]),
        (Provider::Scoop, PackageAction::Upgrade { id, .. }) => {
            ("scoop", vec!["update", id.as_str()])
        }
        (Provider::Scoop, PackageAction::UpgradeAll) => ("scoop", vec!["update", "*"]),
        (Provider::Scoop, PackageAction::Diagnostics) => ("scoop", vec!["checkup"]),
        (Provider::Choco, PackageAction::Upgrade { id, .. }) => {
            ("choco", vec!["upgrade", "-y", id.as_str()])
        }
        (Provider::Choco, PackageAction::UpgradeAll) => ("choco", vec!["upgrade", "-y", "--all"]),
        (Provider::Choco, PackageAction::Diagnostics) => {
            return Err(PlatformError::Unsupported("choco.diagnostics".to_string()));
        }
    };
    Ok((program, args.into_iter().map(ToString::to_string).collect()))
}

/// Checks whether a line of package-manager output indicates interactive input is needed.
pub fn looks_interactive(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("password:")
        || lower.contains("sudo:")
        || lower.contains("sudo password")
        || lower.contains("terminal is required")
        || lower.contains("no tty present")
        || lower.contains("press return")
        || lower.contains("press enter")
        || lower.contains("[y/n]")
        || lower.contains("(y/n)")
}

/// Runs a package manager action in the background, streaming output lines.
pub fn run_streaming<F>(
    provider: Provider,
    action: &PackageAction,
    cancel: Arc<AtomicBool>,
    mut on_line: F,
) -> Result<PackageRunOutcome, PlatformError>
where
    F: FnMut(&str) + Send,
{
    let (program, args) = provider_program_and_args(provider, action)?;
    let mut command = Command::new(program);
    command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if provider == Provider::Brew {
        command
            .env("HOMEBREW_NO_AUTO_UPDATE", "1")
            .env("HOMEBREW_NO_ENV_HINTS", "1")
            .env("NONINTERACTIVE", "1");
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    let out_handle = stdout.map(|pipe| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        })
    });
    let err_handle = stderr.map(|pipe| {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        })
    });
    drop(tx);

    let mut tail = VecDeque::<String>::with_capacity(MAX_TAIL_LINES);
    let mut needs_terminal = false;
    let mut cancelled = false;
    let deadline = Instant::now() + RUN_TIMEOUT;

    let drain_lines = |needs_terminal: &mut bool, tail: &mut VecDeque<String>, on_line: &mut F| {
        while let Ok(raw) = rx.try_recv() {
            let line = raw.trim().to_string();
            if line.is_empty() {
                continue;
            }
            if looks_interactive(&line) {
                *needs_terminal = true;
            }
            if tail.len() == MAX_TAIL_LINES {
                tail.pop_front();
            }
            tail.push_back(line.clone());
            on_line(&line);
        }
    };

    let exit_status = loop {
        drain_lines(&mut needs_terminal, &mut tail, &mut on_line);
        if cancel.load(Ordering::Relaxed) {
            cancelled = true;
            let _ = child.kill();
            let status = child.wait().ok();
            break status;
        }
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(handle) = out_handle {
                        let _ = handle.join();
                    }
                    if let Some(handle) = err_handle {
                        let _ = handle.join();
                    }
                    drain_lines(&mut needs_terminal, &mut tail, &mut on_line);
                    return Err(PlatformError::LaunchFailed(format!("{program} timed out")));
                }
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(error) => return Err(PlatformError::Io(error)),
        }
    };

    if let Some(handle) = out_handle {
        let _ = handle.join();
    }
    if let Some(handle) = err_handle {
        let _ = handle.join();
    }
    drain_lines(&mut needs_terminal, &mut tail, &mut on_line);

    let exit_code = exit_status.and_then(|status| status.code());
    let success = !cancelled && exit_status.is_some_and(|status| status.success());
    Ok(PackageRunOutcome {
        success,
        cancelled,
        needs_terminal: !success && needs_terminal,
        exit_code,
        tail_lines: tail.into_iter().collect(),
    })
}

/// Sends a native OS notification without invoking a shell.
pub fn send_system_notification(title: &str, body: &str) {
    send_system_notification_impl(title, body);
}

#[cfg(target_os = "macos")]
fn send_system_notification_impl(title: &str, body: &str) {
    let script =
        "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run";
    let _ = Command::new("/usr/bin/osascript")
        .args(["-e", script, title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(not(target_os = "macos"))]
fn send_system_notification_impl(_title: &str, _body: &str) {}

/// Carries out an action of a provider in a terminal window.
pub fn run_action(provider: Provider, action: PackageAction) -> Result<(), PlatformError> {
    let command = provider_command(provider, &action)?;
    open_in_terminal(&command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_commands_of_homebrew() {
        let formula = PackageAction::Upgrade {
            id: "git".to_string(),
            kind: PackageKind::Formula,
            state: PackageState::Upgradable,
        };
        assert_eq!(
            provider_command(Provider::Brew, &formula).unwrap(),
            "brew upgrade git"
        );
        let cask = PackageAction::Upgrade {
            id: "firefox".to_string(),
            kind: PackageKind::Cask,
            state: PackageState::Upgradable,
        };
        assert_eq!(
            provider_command(Provider::Brew, &cask).unwrap(),
            "brew upgrade --cask firefox"
        );
        let broken = PackageAction::Upgrade {
            id: "openssl@3".to_string(),
            kind: PackageKind::Formula,
            state: PackageState::Broken,
        };
        assert_eq!(
            provider_command(Provider::Brew, &broken).unwrap(),
            "brew reinstall openssl@3"
        );
        assert_eq!(
            provider_command(Provider::Brew, &PackageAction::Diagnostics).unwrap(),
            "brew doctor"
        );
    }

    #[test]
    fn builds_the_commands_of_the_windows_providers() {
        let winget = PackageAction::Upgrade {
            id: "Git.Git".to_string(),
            kind: PackageKind::Program,
            state: PackageState::Upgradable,
        };
        let command = provider_command(Provider::Winget, &winget).unwrap();
        assert!(command.starts_with("winget upgrade --id Git.Git"));
        let scoop = PackageAction::Upgrade {
            id: "git".to_string(),
            kind: PackageKind::Program,
            state: PackageState::Upgradable,
        };
        assert_eq!(
            provider_command(Provider::Scoop, &scoop).unwrap(),
            "scoop update git"
        );
        let choco = PackageAction::Upgrade {
            id: "git".to_string(),
            kind: PackageKind::Program,
            state: PackageState::Upgradable,
        };
        assert_eq!(
            provider_command(Provider::Choco, &choco).unwrap(),
            "choco upgrade -y git"
        );
    }

    #[test]
    fn refuses_an_id_that_could_carry_another_command() {
        let action = PackageAction::Upgrade {
            id: "git; rm -rf ~".to_string(),
            kind: PackageKind::Formula,
            state: PackageState::Upgradable,
        };
        assert!(provider_command(Provider::Brew, &action).is_err());
        assert!(provider_command(Provider::Scoop, &action).is_err());
        assert!(provider_command(Provider::Winget, &action).is_err());
        assert!(provider_command(Provider::Choco, &action).is_err());
    }

    #[test]
    fn reads_the_version_out_of_what_a_provider_printed() {
        assert_eq!(version_of("Homebrew 4.3.0\n"), "4.3.0");
        assert_eq!(version_of("v1.8.1911\n"), "1.8.1911");
        assert_eq!(version_of(""), "");
    }

    #[test]
    fn detects_interactive_prompts_in_output() {
        assert!(looks_interactive("Password:"));
        assert!(looks_interactive(
            "sudo: a terminal is required to read the password"
        ));
        assert!(looks_interactive("Proceed? [y/N]"));
        assert!(!looks_interactive(
            "==> Downloading https://example.com/pkg.tar.gz"
        ));
        assert!(!looks_interactive(
            "==> Pouring git--2.45.0.arm64_sonoma.bottle.tar.gz"
        ));
    }

    #[test]
    fn builds_direct_args_without_shell() {
        let action = PackageAction::Upgrade {
            id: "ripgrep".to_string(),
            kind: PackageKind::Formula,
            state: PackageState::Upgradable,
        };
        let (program, args) = provider_program_and_args(Provider::Brew, &action).unwrap();
        assert_eq!(program, "brew");
        assert_eq!(args, vec!["upgrade", "ripgrep"]);
    }
}
