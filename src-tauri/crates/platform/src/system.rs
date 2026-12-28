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
fn execute_impl(action: SystemAction) -> Result<(), PlatformError> {
    use std::process::Command;

    let mut command = match action {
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
            cmd.args([
                "-e",
                r#"tell application "Finder"
                    if (count items of trash) > 0 then empty trash
                end tell"#,
            ]);
            cmd
        }
    };

    let output = command.output()?;
    if output.status.success() {
        Ok(())
    } else if command.get_program() == "/usr/bin/osascript" && automation_denied(&output.stderr) {
        Err(PlatformError::AutomationDenied)
    } else {
        Err(PlatformError::LaunchFailed(action.as_str().to_string()))
    }
}

#[cfg(target_os = "macos")]
fn automation_denied(stderr: &[u8]) -> bool {
    // osascript appends the numeric Apple Event error in every system language.
    String::from_utf8_lossy(stderr)
        .trim_end()
        .ends_with("(-1743)")
}

#[cfg(target_os = "windows")]
fn execute_impl(action: SystemAction) -> Result<(), PlatformError> {
    use std::process::Command;

    let mut command = match action {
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

    let status = command.status()?;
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
}
