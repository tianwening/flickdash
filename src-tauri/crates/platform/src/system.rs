use crate::PlatformError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAction {
    LockScreen,
    Sleep,
    Restart,
    ShutDown,
    LogOut,
    ScreenSaver,
    ToggleAppearance,
    EmptyTrash,
}

impl SystemAction {
    pub const ALL: &'static [SystemAction] = &[
        SystemAction::LockScreen,
        SystemAction::Sleep,
        SystemAction::Restart,
        SystemAction::ShutDown,
        SystemAction::LogOut,
        SystemAction::ScreenSaver,
        SystemAction::ToggleAppearance,
        SystemAction::EmptyTrash,
    ];

    pub fn requires_confirmation(self) -> bool {
        matches!(
            self,
            Self::Restart | Self::ShutDown | Self::LogOut | Self::EmptyTrash
        )
    }

    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "system.lock-screen" => Some(Self::LockScreen),
            "system.sleep" => Some(Self::Sleep),
            "system.restart" => Some(Self::Restart),
            "system.shut-down" => Some(Self::ShutDown),
            "system.log-out" => Some(Self::LogOut),
            "system.screensaver" => Some(Self::ScreenSaver),
            "system.toggle-appearance" => Some(Self::ToggleAppearance),
            "system.empty-trash" => Some(Self::EmptyTrash),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LockScreen => "system.lock-screen",
            Self::Sleep => "system.sleep",
            Self::Restart => "system.restart",
            Self::ShutDown => "system.shut-down",
            Self::LogOut => "system.log-out",
            Self::ScreenSaver => "system.screensaver",
            Self::ToggleAppearance => "system.toggle-appearance",
            Self::EmptyTrash => "system.empty-trash",
        }
    }

    pub fn failure_code(self, error: &PlatformError) -> &'static str {
        match error {
            PlatformError::Unsupported(_) => "error.system.unsupported",
            PlatformError::AutomationDenied => "error.system.automation_denied",
            _ => match self {
                Self::LockScreen => "error.system.lock_screen_failed",
                Self::Sleep => "error.system.sleep_failed",
                Self::Restart => "error.system.restart_failed",
                Self::ShutDown => "error.system.shut_down_failed",
                Self::LogOut => "error.system.log_out_failed",
                Self::ScreenSaver => "error.system.screensaver_failed",
                Self::ToggleAppearance => "error.system.toggle_appearance_failed",
                Self::EmptyTrash => "error.system.empty_trash_failed",
            },
        }
    }
}

pub fn execute(action: SystemAction) -> Result<(), PlatformError> {
    execute_impl(action)
}

#[cfg(target_os = "macos")]
const EMPTY_TRASH_SCRIPT: &str = r#"tell application "Finder"
    if (count items of trash) > 0 then empty trash
end tell"#;

#[cfg(target_os = "macos")]
fn command_for_action(action: SystemAction) -> std::process::Command {
    use std::process::Command;

    match action {
        SystemAction::LockScreen => {
            let mut cmd = Command::new("/usr/bin/pmset");
            cmd.arg("displaysleepnow");
            cmd
        }
        SystemAction::Sleep => {
            let mut cmd = Command::new("/usr/bin/pmset");
            cmd.arg("sleepnow");
            cmd
        }
        SystemAction::Restart => {
            let mut cmd = Command::new("/usr/bin/osascript");
            cmd.args(["-e", "tell application \"System Events\" to restart"]);
            cmd
        }
        SystemAction::ShutDown => {
            let mut cmd = Command::new("/usr/bin/osascript");
            cmd.args(["-e", "tell application \"System Events\" to shut down"]);
            cmd
        }
        SystemAction::LogOut => {
            let mut cmd = Command::new("/usr/bin/osascript");
            cmd.args(["-e", "tell application \"System Events\" to log out"]);
            cmd
        }
        SystemAction::ScreenSaver => {
            let mut cmd = Command::new("/usr/bin/open");
            cmd.args(["-a", "ScreenSaverEngine"]);
            cmd
        }
        SystemAction::ToggleAppearance => {
            let mut cmd = Command::new("/usr/bin/osascript");
            cmd.args([
                "-e",
                "tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode",
            ]);
            cmd
        }
        SystemAction::EmptyTrash => {
            let mut cmd = Command::new("/usr/bin/osascript");
            // Finder can reject an empty Trash with error -128.
            cmd.args(["-e", EMPTY_TRASH_SCRIPT]);
            cmd
        }
    }
}

#[cfg(target_os = "macos")]
fn system_outcome(
    action: SystemAction,
    program_is_osascript: bool,
    success: bool,
    stderr: &[u8],
) -> Result<(), PlatformError> {
    if success {
        Ok(())
    } else if program_is_osascript && automation_denied(stderr) {
        Err(PlatformError::AutomationDenied)
    } else {
        Err(PlatformError::LaunchFailed(action.as_str().to_string()))
    }
}

#[cfg(target_os = "macos")]
fn execute_impl(action: SystemAction) -> Result<(), PlatformError> {
    let mut command = command_for_action(action);
    let output = command.output()?;
    system_outcome(
        action,
        command.get_program() == "/usr/bin/osascript",
        output.status.success(),
        &output.stderr,
    )
}

/// Starts a system action without waiting for it to finish.
///
/// Some actions wait on another application: emptying the Trash keeps Finder
/// busy for as long as a full Trash takes, shows its own dialogs for locked
/// files and plays the completion sound itself; System Events can prompt for
/// Automation access. This returns once the helper process has started, so
/// the caller can release its window instead of holding the UI thread.
/// `on_finish` runs on a worker thread when the helper exits, with the
/// failure `execute` would have reported (`AutomationDenied` when macOS
/// refused automation, otherwise `LaunchFailed`).
///
/// Returns `Err` synchronously only when the helper cannot be started at all.
#[cfg(target_os = "macos")]
pub fn execute_detached<F>(action: SystemAction, on_finish: F) -> Result<(), PlatformError>
where
    F: FnOnce(Result<(), PlatformError>) + Send + 'static,
{
    use std::process::Stdio;

    let mut command = command_for_action(action);
    let program_is_osascript = command.get_program() == "/usr/bin/osascript";
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| PlatformError::LaunchFailed(action.as_str().to_string()))?;

    std::thread::spawn(move || {
        let outcome = match child.wait_with_output() {
            Ok(output) => system_outcome(
                action,
                program_is_osascript,
                output.status.success(),
                &output.stderr,
            ),
            Err(_) => Err(PlatformError::LaunchFailed(action.as_str().to_string())),
        };
        on_finish(outcome);
    });
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn execute_detached<F>(action: SystemAction, on_finish: F) -> Result<(), PlatformError>
where
    F: FnOnce(Result<(), PlatformError>) + Send + 'static,
{
    execute(action)?;
    on_finish(Ok(()));
    Ok(())
}

#[cfg(target_os = "macos")]
fn automation_denied(stderr: &[u8]) -> bool {
    // osascript appends the numeric Apple Event error in every system language.
    String::from_utf8_lossy(stderr)
        .trim_end()
        .ends_with("(-1743)")
}

#[cfg(target_os = "windows")]
fn windows_command(action: SystemAction) -> Result<std::process::Command, PlatformError> {
    use std::process::Command;

    let command = match action {
        SystemAction::LockScreen => {
            let mut cmd = Command::new("rundll32.exe");
            cmd.arg("user32.dll,LockWorkStation");
            cmd
        }
        SystemAction::Sleep => {
            let mut cmd = Command::new("rundll32.exe");
            cmd.args(["powrprof.dll,SetSuspendState", "0,1,0"]);
            cmd
        }
        SystemAction::Restart => {
            let mut cmd = Command::new("shutdown.exe");
            cmd.args(["/r", "/t", "0"]);
            cmd
        }
        SystemAction::ShutDown => {
            let mut cmd = Command::new("shutdown.exe");
            cmd.args(["/s", "/t", "0"]);
            cmd
        }
        SystemAction::LogOut => {
            let mut cmd = Command::new("shutdown.exe");
            cmd.arg("/l");
            cmd
        }
        SystemAction::ScreenSaver => {
            return Err(PlatformError::Unsupported(action.as_str().to_string()));
        }
        SystemAction::ToggleAppearance | SystemAction::EmptyTrash => {
            return Err(PlatformError::Unsupported(action.as_str().to_string()));
        }
    };

    Ok(command)
}

#[cfg(target_os = "windows")]
pub fn execute_detached<F>(action: SystemAction, on_finish: F) -> Result<(), PlatformError>
where
    F: FnOnce(Result<(), PlatformError>) + Send + 'static,
{
    let mut child = windows_command(action)?.spawn()?;
    std::thread::spawn(move || {
        let result = child
            .wait()
            .map_err(PlatformError::from)
            .and_then(|status| {
                if status.success() {
                    Ok(())
                } else {
                    Err(PlatformError::LaunchFailed(action.as_str().into()))
                }
            });
        on_finish(result);
    });
    Ok(())
}

#[cfg(target_os = "windows")]
fn execute_impl(action: SystemAction) -> Result<(), PlatformError> {
    let status = windows_command(action)?.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(action.as_str().to_string()))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn execute_impl(action: SystemAction) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported(action.as_str().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_interrupting_or_destructive_commands_require_approval() {
        let ids = SystemAction::ALL
            .iter()
            .copied()
            .filter(|a| a.requires_confirmation())
            .map(SystemAction::as_str)
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "system.restart",
                "system.shut-down",
                "system.log-out",
                "system.empty-trash"
            ]
        );
    }

    #[test]
    fn parses_all_system_actions_round_trip() {
        for action in SystemAction::ALL {
            let id = action.as_str();
            assert_eq!(SystemAction::parse(id), Some(*action));
        }
        assert_eq!(SystemAction::parse("system.unknown"), None);
        assert_eq!(SystemAction::parse("window.left"), None);
    }

    #[test]
    fn system_action_failures_have_specific_codes() {
        let failed = PlatformError::LaunchFailed(String::new());
        let unsupported = PlatformError::Unsupported(String::new());
        let codes: std::collections::HashSet<_> = SystemAction::ALL
            .iter()
            .map(|action| action.failure_code(&failed))
            .collect();
        assert_eq!(codes.len(), SystemAction::ALL.len());
        assert_eq!(
            SystemAction::EmptyTrash.failure_code(&failed),
            "error.system.empty_trash_failed"
        );
        assert_eq!(
            SystemAction::EmptyTrash.failure_code(&unsupported),
            "error.system.unsupported"
        );
        assert_eq!(
            SystemAction::EmptyTrash.failure_code(&PlatformError::AutomationDenied),
            "error.system.automation_denied"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn automation_denial_is_identified_by_code() {
        assert!(automation_denied(
            b"0:32: execution error: Finder (-1743)\n"
        ));
        assert!(automation_denied(
            "0:32: 执行错误：Finder (-1743)\n".as_bytes()
        ));
        assert!(!automation_denied(
            b"0:32: execution error: Finder (-128)\n"
        ));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn empty_trash_command_keeps_count_guard() {
        let command = command_for_action(SystemAction::EmptyTrash);
        let script = command
            .get_args()
            .filter_map(|arg| arg.to_str())
            .find(|arg| arg.contains("empty trash"))
            .expect("empty trash script argument");
        assert!(script.contains("count items of trash"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn detached_system_outcomes_match_execute_errors() {
        assert!(system_outcome(SystemAction::EmptyTrash, true, true, b"").is_ok());
        assert!(matches!(
            system_outcome(
                SystemAction::EmptyTrash,
                true,
                false,
                b"0:32: execution error: Finder (-1743)\n"
            ),
            Err(PlatformError::AutomationDenied)
        ));
        assert!(matches!(
            system_outcome(
                SystemAction::EmptyTrash,
                true,
                false,
                b"0:32: execution error: Finder (-128)\n"
            ),
            Err(PlatformError::LaunchFailed(_))
        ));
        assert!(matches!(
            system_outcome(
                SystemAction::ToggleAppearance,
                false,
                false,
                b"0:32: execution error: System Events (-1743)\n"
            ),
            Err(PlatformError::LaunchFailed(_))
        ));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn detached_empty_trash_is_unsupported_off_macos() {
        let called = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = called.clone();
        let result = execute_detached(SystemAction::EmptyTrash, move |_| {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        assert!(matches!(result, Err(PlatformError::Unsupported(_))));
        assert!(!called.load(std::sync::atomic::Ordering::SeqCst));
    }
}
