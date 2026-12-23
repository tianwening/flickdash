use crate::PlatformError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAction {
    LockScreen,
    Sleep,
    ToggleAppearance,
    EmptyTrash,
}

impl SystemAction {
    pub const ALL: &'static [SystemAction] = &[
        SystemAction::LockScreen,
        SystemAction::Sleep,
        SystemAction::ToggleAppearance,
        SystemAction::EmptyTrash,
    ];

    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "system.lock-screen" => Some(Self::LockScreen),
            "system.sleep" => Some(Self::Sleep),
            "system.toggle-appearance" => Some(Self::ToggleAppearance),
            "system.empty-trash" => Some(Self::EmptyTrash),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LockScreen => "system.lock-screen",
            Self::Sleep => "system.sleep",
            Self::ToggleAppearance => "system.toggle-appearance",
            Self::EmptyTrash => "system.empty-trash",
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
            cmd.args(["-e", "tell application \"Finder\" to empty trash"]);
            cmd
        }
    };

    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(action.as_str().to_string()))
    }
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
}
