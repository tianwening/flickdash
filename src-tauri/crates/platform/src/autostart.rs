//! Thin cross-platform adapter for "start Flickdash when the user logs in".
//!
//! The launcher is useful only when it is reachable, so the user can ask the
//! system to start it on the next login. macOS gets a per-user launch agent
//! in `~/Library/LaunchAgents`; Windows gets a value in the `Run` key of the
//! current user.
//!
//! The module keeps the decision logic in pure functions so the behaviour can
//! be tested on a machine that is not the one that would log in. Nothing here
//! touches the current system until [`set_enabled`] is called.

use std::path::{Path, PathBuf};

use thiserror::Error;

/// Label of the macOS launch agent, and the file name it gets.
pub const AGENT_LABEL: &str = "dev.flickdash.flickdash";

/// Name of the Windows `Run` value.
pub const WINDOWS_VALUE_NAME: &str = "Flickdash";

/// The `Run` key of the current user.
pub const WINDOWS_RUN_KEY: &str =
    r"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run";

/// A command that the adapter would run, kept as data so it can be checked
/// without running it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Error)]
pub enum AutostartError {
    #[error("launch at login is not supported on this platform")]
    Unsupported,
    #[error("failed to locate the current executable")]
    ExecutablePath,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("command failed: {0}")]
    CommandFailed(String),
}

/// The launch agent file macOS reads, as text.
///
/// The executable path is embedded in XML, so the characters that XML cares
/// about are escaped.
pub fn agent_plist_contents(exe: &Path) -> String {
    let path = escape_xml(&exe.to_string_lossy());
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
    );
    out.push_str("<plist version=\"1.0\">\n");
    out.push_str("<dict>\n");
    out.push_str("  <key>Label</key>\n");
    out.push_str(&format!("  <string>{AGENT_LABEL}</string>\n"));
    out.push_str("  <key>ProgramArguments</key>\n");
    out.push_str("  <array>\n");
    out.push_str(&format!("    <string>{path}</string>\n"));
    out.push_str("  </array>\n");
    out.push_str("  <key>RunAtLoad</key>\n");
    out.push_str("  <true/>\n");
    out.push_str("  <key>KeepAlive</key>\n");
    out.push_str("  <false/>\n");
    out.push_str("</dict>\n");
    out.push_str("</plist>\n");
    out
}

/// The path of the launch agent file for a given home directory.
pub fn agent_plist_path(home: &Path) -> PathBuf {
    home.join("Library")
        .join("LaunchAgents")
        .join(format!("{AGENT_LABEL}.plist"))
}

/// The command that loads the launch agent on macOS.
pub fn macos_load_command(plist: &Path) -> CommandSpec {
    CommandSpec {
        program: "/bin/launchctl".to_string(),
        args: vec![
            "load".to_string(),
            "-w".to_string(),
            plist.to_string_lossy().to_string(),
        ],
    }
}

/// The command that unloads the launch agent on macOS.
pub fn macos_unload_command(plist: &Path) -> CommandSpec {
    CommandSpec {
        program: "/bin/launchctl".to_string(),
        args: vec![
            "unload".to_string(),
            "-w".to_string(),
            plist.to_string_lossy().to_string(),
        ],
    }
}

/// The command that writes the `Run` value on Windows.
pub fn windows_add_command(exe: &Path) -> CommandSpec {
    CommandSpec {
        program: "reg.exe".to_string(),
        args: vec![
            "ADD".to_string(),
            WINDOWS_RUN_KEY.to_string(),
            "/v".to_string(),
            WINDOWS_VALUE_NAME.to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            exe.to_string_lossy().to_string(),
            "/f".to_string(),
        ],
    }
}

/// The command that removes the `Run` value on Windows.
pub fn windows_remove_command() -> CommandSpec {
    CommandSpec {
        program: "reg.exe".to_string(),
        args: vec![
            "DELETE".to_string(),
            WINDOWS_RUN_KEY.to_string(),
            "/v".to_string(),
            WINDOWS_VALUE_NAME.to_string(),
            "/f".to_string(),
        ],
    }
}

/// The command that reads the `Run` value on Windows.
pub fn windows_query_command() -> CommandSpec {
    CommandSpec {
        program: "reg.exe".to_string(),
        args: vec![
            "QUERY".to_string(),
            WINDOWS_RUN_KEY.to_string(),
            "/v".to_string(),
            WINDOWS_VALUE_NAME.to_string(),
        ],
    }
}

/// Whether the system is set to start Flickdash on the next login.
pub fn is_enabled() -> Result<bool, AutostartError> {
    #[cfg(target_os = "macos")]
    {
        let home = home_dir().ok_or(AutostartError::ExecutablePath)?;
        Ok(agent_plist_path(&home).is_file())
    }
    #[cfg(target_os = "windows")]
    {
        let spec = windows_query_command();
        let status = std::process::Command::new(&spec.program)
            .args(&spec.args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        Ok(status.success())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Err(AutostartError::Unsupported)
    }
}

/// Turns launch at login on or off for the current user.
pub fn set_enabled(enabled: bool) -> Result<(), AutostartError> {
    let exe = std::env::current_exe().map_err(|_| AutostartError::ExecutablePath)?;
    set_enabled_for(enabled, &exe)
}

/// Turns launch at login on or off, starting the given executable.
pub fn set_enabled_for(enabled: bool, exe: &Path) -> Result<(), AutostartError> {
    #[cfg(target_os = "macos")]
    {
        let home = home_dir().ok_or(AutostartError::ExecutablePath)?;
        let plist = agent_plist_path(&home);
        if enabled {
            if let Some(parent) = plist.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&plist, agent_plist_contents(exe))?;
            // The agent may already be loaded; a failure here is not fatal
            // because the next login reads the file either way.
            let _ = run(macos_load_command(&plist));
        } else {
            let _ = run(macos_unload_command(&plist));
            let _ = std::fs::remove_file(&plist);
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let spec = if enabled {
            windows_add_command(exe)
        } else {
            windows_remove_command()
        };
        run(spec)?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = enabled;
        let _ = exe;
        Err(AutostartError::Unsupported)
    }
}

#[cfg(target_os = "macos")]
fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn run(spec: CommandSpec) -> Result<(), AutostartError> {
    let status = std::process::Command::new(&spec.program)
        .args(&spec.args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(AutostartError::CommandFailed(spec.program))
    }
}

/// Escapes the characters that would break the XML of the launch agent.
fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for character in raw.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(character),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launch_agent_points_at_the_executable_and_runs_at_load() {
        let plist = agent_plist_contents(Path::new("/Applications/Flickdash.app/Flickdash"));
        assert!(plist.contains("<string>dev.flickdash.flickdash</string>"));
        assert!(plist.contains("<string>/Applications/Flickdash.app/Flickdash</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n  <true/>"));
    }

    #[test]
    fn the_launch_agent_escapes_paths_that_contain_xml_characters() {
        let plist = agent_plist_contents(Path::new(r#"/Users/a&b/<App>/Flickdash"#));
        assert!(plist.contains("a&amp;b"));
        assert!(plist.contains("&lt;App&gt;"));
        assert!(!plist.contains("<App>"));
    }

    #[test]
    fn the_launch_agent_escapes_quotes_and_preserves_spaces_and_unicode() {
        let exe = Path::new(r#"/Users/my user/Apps/"Flick's" & <Dash>/应用/Flickdash"#);
        let plist = agent_plist_contents(exe);
        assert!(plist.contains(
            "<string>/Users/my user/Apps/&quot;Flick&apos;s&quot; &amp; &lt;Dash&gt;/应用/Flickdash</string>"
        ));
        assert!(!plist.contains(r#""Flick's""#));
        assert!(!plist.contains("<Dash>"));
    }

    #[test]
    fn command_specs_preserve_spaces_and_special_characters_in_paths() {
        let home = Path::new("/Users/Jane O'Connor/My Home");
        let plist = agent_plist_path(home);
        assert_eq!(
            plist,
            PathBuf::from(
                "/Users/Jane O'Connor/My Home/Library/LaunchAgents/dev.flickdash.flickdash.plist"
            )
        );

        let load = macos_load_command(&plist);
        assert_eq!(load.args[2], plist.to_string_lossy());

        let win_exe = Path::new(r#"C:\Program Files (x86)\Flick & Dash\Flickdash.exe"#);
        let add = windows_add_command(win_exe);
        assert_eq!(
            add.args[7],
            r#"C:\Program Files (x86)\Flick & Dash\Flickdash.exe"#
        );
    }

    #[test]
    fn the_launch_agent_lives_in_the_launch_agents_folder_of_the_user() {
        let path = agent_plist_path(Path::new("/Users/tester"));
        assert_eq!(
            path,
            PathBuf::from("/Users/tester/Library/LaunchAgents/dev.flickdash.flickdash.plist")
        );
    }

    #[test]
    fn the_macos_commands_use_launchctl_and_the_agent_file() {
        let load = macos_load_command(Path::new("/tmp/dev.flickdash.flickdash.plist"));
        assert_eq!(load.program, "/bin/launchctl");
        assert_eq!(load.args[0], "load");
        assert_eq!(load.args[1], "-w");
        assert_eq!(load.args[2], "/tmp/dev.flickdash.flickdash.plist");

        let unload = macos_unload_command(Path::new("/tmp/dev.flickdash.flickdash.plist"));
        assert_eq!(unload.args[0], "unload");
        assert_eq!(unload.args[2], "/tmp/dev.flickdash.flickdash.plist");
    }

    #[test]
    fn the_windows_commands_write_and_remove_the_run_value() {
        let add = windows_add_command(Path::new(r"C:\Program Files\Flickdash\Flickdash.exe"));
        assert_eq!(add.program, "reg.exe");
        assert_eq!(add.args[0], "ADD");
        assert_eq!(add.args[1], WINDOWS_RUN_KEY);
        assert_eq!(add.args[3], "Flickdash");
        assert_eq!(add.args[5], "REG_SZ");
        assert_eq!(add.args[7], r"C:\Program Files\Flickdash\Flickdash.exe");

        let remove = windows_remove_command();
        assert_eq!(remove.args[0], "DELETE");
        assert_eq!(remove.args[3], "Flickdash");

        let query = windows_query_command();
        assert_eq!(query.args[0], "QUERY");
    }
}
