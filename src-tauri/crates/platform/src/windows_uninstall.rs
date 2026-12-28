//! Windows uninstalling of applications.
//!
//! Windows Installer keeps the list of the installed programs in the
//! registry, and every installer writes the command that removes the
//! program again. The launcher reads that list and runs that command, so a
//! program is removed the way its own maker removes it — the files of an
//! MSI package belong to Windows Installer, not to us.

#[cfg(target_os = "windows")]
#[cfg(target_os = "windows")]
use crate::uninstall::UninstallEntry;
#[cfg(target_os = "windows")]
use crate::PlatformError;

#[cfg(target_os = "windows")]
fn installation_id(
    tag: &str,
    name: &str,
    fields: (&str, &str, &str, &str, Option<&str>),
) -> String {
    use std::hash::{Hash, Hasher};
    let mut identity = std::collections::hash_map::DefaultHasher::new();
    fields.hash(&mut identity);
    format!("{tag}:{:016x}:{name}", identity.finish())
}

/// The roots the installed programs are read from.
#[cfg(target_os = "windows")]
const REGISTRY_ROOTS: &[(&str, &str)] = &[
    (
        "hklm64",
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ),
    (
        "hklm32",
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ),
    (
        "hkcu",
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
    ),
];

/// The command that removes a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallCommand {
    pub program: String,
    pub arguments: Vec<String>,
    /// True when the command runs without a window.
    pub silent: bool,
}

/// Splits a command line into its parts, keeping quoted parts together.
pub fn split_command_line(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_content = false;
    for character in line.chars() {
        match character {
            '"' => {
                in_quotes = !in_quotes;
                has_content = true;
            }
            character if character.is_whitespace() && !in_quotes => {
                if has_content {
                    parts.push(std::mem::take(&mut current));
                    has_content = false;
                }
            }
            character => {
                current.push(character);
                has_content = true;
            }
        }
    }
    if has_content {
        parts.push(current);
    }
    parts
}

/// The identifier of an MSI package inside an uninstall string.
pub fn msiexec_identifier(command: &str) -> Option<String> {
    let lower = command.to_lowercase();
    if !lower.contains("msiexec") {
        return None;
    }
    let start = command.find('{')?;
    let end = command[start..].find('}')? + start + 1;
    Some(command[start..end].to_string())
}

/// Builds the command that removes a program.
pub fn uninstall_command(uninstall_string: &str, quiet: Option<&str>) -> Option<UninstallCommand> {
    let quiet = quiet
        .map(|value| value.trim())
        .filter(|value| !value.is_empty());
    let source = quiet.unwrap_or(uninstall_string.trim());
    if source.is_empty() {
        return None;
    }
    let parts = split_command_line(source);
    let program = parts.first()?.clone();
    let arguments: Vec<String> = parts.into_iter().skip(1).collect();
    // A quiet command of the installer is used as it is.
    if quiet.is_some() {
        return Some(UninstallCommand {
            program,
            arguments,
            silent: true,
        });
    }
    // An MSI package is removed by Windows Installer itself, and it can be
    // removed without a window.
    if let Some(identifier) = msiexec_identifier(source) {
        return Some(UninstallCommand {
            program: "msiexec.exe".to_string(),
            arguments: vec![format!("/x{identifier}"), "/qn".to_string()],
            silent: true,
        });
    }
    Some(UninstallCommand {
        program,
        arguments,
        silent: false,
    })
}

/// A wide string with its terminator.
#[cfg(target_os = "windows")]
fn wide(text: &str) -> Vec<u16> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    units
}

/// Lists the installed programs of the machine.
#[cfg(target_os = "windows")]
pub fn list_installed_applications() -> Vec<UninstallEntry> {
    let mut entries = Vec::new();
    for (tag, path) in REGISTRY_ROOTS {
        let Some(key) = open_uninstall_key(tag, path) else {
            continue;
        };
        for name in subkeys(key) {
            let Some(sub) = open_subkey(key, &name) else {
                continue;
            };
            let display_name = read_string(sub, "DisplayName");
            let uninstall = read_string(sub, "UninstallString");
            let quiet = read_string(sub, "QuietUninstallString");
            let version = read_string(sub, "DisplayVersion").unwrap_or_default();
            let location = read_string(sub, "InstallLocation").unwrap_or_default();
            let system = read_dword(sub, "SystemComponent") == Some(1);
            close_key(sub);
            let Some(display_name) = display_name else {
                continue;
            };
            if system || uninstall.is_none() {
                continue;
            }
            entries.push(UninstallEntry {
                id: installation_id(
                    tag,
                    &name,
                    (
                        &display_name,
                        &version,
                        &location,
                        uninstall.as_deref().unwrap_or_default(),
                        quiet.as_deref(),
                    ),
                ),
                name: display_name,
                version,
                location,
            });
        }
        close_key(key);
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    entries
}

/// Removes a program by running the command its installer registered.
#[cfg(target_os = "windows")]
pub fn uninstall_application(id: &str) -> Result<(), PlatformError> {
    let (tag, name) = split_id(id)?;
    let path = REGISTRY_ROOTS
        .iter()
        .find(|(root, _)| *root == tag)
        .map(|(_, path)| *path)
        .ok_or_else(|| PlatformError::OpenFailed(format!("unknown application {id}")))?;
    let Some(key) = open_uninstall_key(&tag, path) else {
        return Err(PlatformError::OpenFailed(format!(
            "the program list of {id} is gone"
        )));
    };
    let sub = open_subkey(key, &name);
    close_key(key);
    let (uninstall, quiet) = match sub {
        Some(sub) => {
            let uninstall = read_string(sub, "UninstallString");
            let quiet = read_string(sub, "QuietUninstallString");
            let display = read_string(sub, "DisplayName");
            let version = read_string(sub, "DisplayVersion").unwrap_or_default();
            let location = read_string(sub, "InstallLocation").unwrap_or_default();
            let system = read_dword(sub, "SystemComponent") == Some(1);
            close_key(sub);
            if system
                || display.is_none()
                || installation_id(
                    &tag,
                    &name,
                    (
                        display.as_deref().unwrap_or_default(),
                        &version,
                        &location,
                        uninstall.as_deref().unwrap_or_default(),
                        quiet.as_deref(),
                    ),
                ) != id
            {
                return Err(PlatformError::OpenFailed(
                    "error.uninstall.ambiguous".into(),
                ));
            }
            (uninstall, quiet)
        }
        None => (None, None),
    };
    let uninstall = uninstall
        .ok_or_else(|| PlatformError::OpenFailed(format!("{id} cannot be uninstalled")))?;
    let command = uninstall_command(&uninstall, quiet.as_deref())
        .ok_or_else(|| PlatformError::OpenFailed(format!("{id} cannot be uninstalled")))?;
    let mut process = std::process::Command::new(&command.program);
    process.args(&command.arguments);
    if command.silent {
        // A windowless removal must not steal the focus of the launcher.
        process.env("MSIFASTINSTALL", "1");
    }
    process
        .spawn()
        .map(|_| ())
        .map_err(|error| PlatformError::LaunchFailed(format!("{}: {error}", command.program)))
}

/// Splits the id of an application into its root and its registry name.
#[cfg(target_os = "windows")]
fn split_id(id: &str) -> Result<(String, String), PlatformError> {
    let (tag, name) = id
        .split_once(':')
        .ok_or_else(|| PlatformError::OpenFailed(format!("unknown application {id}")))?;
    let (_, name) = name
        .split_once(':')
        .ok_or_else(|| PlatformError::OpenFailed("error.uninstall.ambiguous".into()))?;
    if name.is_empty() || name.contains(['\\', '/', '\0']) {
        return Err(PlatformError::OpenFailed(
            "error.uninstall.ambiguous".into(),
        ));
    }
    Ok((tag.to_string(), name.to_string()))
}

#[cfg(target_os = "windows")]
fn close_key(key: windows::Win32::System::Registry::HKEY) {
    unsafe {
        let _ = windows::Win32::System::Registry::RegCloseKey(key);
    }
}

#[cfg(target_os = "windows")]
fn open_uninstall_key(tag: &str, path: &str) -> Option<windows::Win32::System::Registry::HKEY> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::{
        RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY,
        KEY_WOW64_64KEY,
    };

    let (root, flags) = match tag {
        "hklm64" => (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
        "hklm32" => (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
        _ => (HKEY_CURRENT_USER, KEY_READ),
    };
    let units = wide(path);
    let mut key: HKEY = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR::from_raw(units.as_ptr()),
            None,
            flags,
            &mut key,
        )
    };
    if status != WIN32_ERROR(0) {
        return None;
    }
    Some(key)
}

#[cfg(target_os = "windows")]
fn open_subkey(
    key: windows::Win32::System::Registry::HKEY,
    name: &str,
) -> Option<windows::Win32::System::Registry::HKEY> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::{RegOpenKeyExW, HKEY, KEY_READ};

    let units = wide(name);
    let mut sub: HKEY = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            key,
            PCWSTR::from_raw(units.as_ptr()),
            None,
            KEY_READ,
            &mut sub,
        )
    };
    if status != WIN32_ERROR(0) {
        return None;
    }
    Some(sub)
}

#[cfg(target_os = "windows")]
fn subkeys(key: windows::Win32::System::Registry::HKEY) -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, WIN32_ERROR};
    use windows::Win32::System::Registry::RegEnumKeyExW;

    let mut names = Vec::new();
    let mut index = 0u32;
    loop {
        let mut buffer = vec![0u16; 512];
        let mut length = buffer.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        if status != WIN32_ERROR(0) {
            break;
        }
        let name = String::from_utf16_lossy(&buffer[..length as usize]);
        if name.is_empty() {
            break;
        }
        names.push(name);
        index += 1;
    }
    names
}

#[cfg(target_os = "windows")]
fn read_string(key: windows::Win32::System::Registry::HKEY, name: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::RegQueryValueExW;

    let units = wide(name);
    let value_name = PCWSTR::from_raw(units.as_ptr());
    let mut size: u32 = 0;
    let status = unsafe { RegQueryValueExW(key, value_name, None, None, None, Some(&mut size)) };
    if status != WIN32_ERROR(0) || size == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (size as usize / 2) + 2];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            value_name,
            None,
            None,
            Some(buffer.as_mut_ptr() as *mut u8),
            Some(&mut size),
        )
    };
    if status != WIN32_ERROR(0) {
        return None;
    }
    let text = String::from_utf16_lossy(&buffer);
    let text = text.trim_end_matches('\0').trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(target_os = "windows")]
fn read_dword(key: windows::Win32::System::Registry::HKEY, name: &str) -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::RegQueryValueExW;

    let units = wide(name);
    let value_name = PCWSTR::from_raw(units.as_ptr());
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegQueryValueExW(
            key,
            value_name,
            None,
            None,
            Some(&mut value as *mut u32 as *mut u8),
            Some(&mut size),
        )
    };
    if status != WIN32_ERROR(0) {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_command_line_keeps_its_parts_together() {
        let parts = split_command_line("\"C:\\Program Files\\App\\uninstall.exe\" /S --quiet");
        assert_eq!(parts[0], "C:\\Program Files\\App\\uninstall.exe");
        assert_eq!(parts[1], "/S");
        assert_eq!(parts[2], "--quiet");
    }

    #[test]
    fn an_msi_package_is_removed_by_windows_installer() {
        let command = uninstall_command("MsiExec.exe /I{1234-5678-ABCD-0000}", None).unwrap();
        assert_eq!(command.program, "msiexec.exe");
        assert_eq!(command.arguments[0], "/x{1234-5678-ABCD-0000}");
        assert!(command.arguments.contains(&"/qn".to_string()));
        assert!(command.silent);
    }

    #[test]
    fn a_quiet_uninstall_string_is_used_as_it_is() {
        let command = uninstall_command(
            "MsiExec.exe /I{1234}",
            Some("\"C:\\Program Files\\App\\uninstall.exe\" /S"),
        )
        .unwrap();
        assert_eq!(command.program, "C:\\Program Files\\App\\uninstall.exe");
        assert_eq!(command.arguments, vec!["/S".to_string()]);
        assert!(command.silent);
    }

    #[test]
    fn an_ordinary_uninstall_string_keeps_its_program_and_arguments() {
        let command =
            uninstall_command("\"C:\\Program Files\\App\\uninstall.exe\" /S", None).unwrap();
        assert_eq!(command.program, "C:\\Program Files\\App\\uninstall.exe");
        assert_eq!(command.arguments, vec!["/S".to_string()]);
        assert!(!command.silent);
    }

    #[test]
    fn an_empty_uninstall_string_is_refused() {
        assert!(uninstall_command("   ", None).is_none());
    }

    #[test]
    fn the_identifier_of_an_msi_package_is_found() {
        assert_eq!(
            msiexec_identifier("MsiExec.exe /X{ABCD-1234}"),
            Some("{ABCD-1234}".to_string())
        );
        assert_eq!(msiexec_identifier("uninstall.exe /S"), None);
    }
}
