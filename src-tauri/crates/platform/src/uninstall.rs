//! Cross-platform uninstalling of applications.
//!
//! macOS moves the application bundle to the Trash, so a mistake can still
//! be undone. Windows runs the uninstaller the installer registered, which
//! is the only way to remove a program cleanly — the files of an MSI
//! package belong to Windows Installer, not to us.
//!
//! Both platforms refuse to touch anything outside the places where
//! applications are installed, and both refuse the running launcher.

use crate::PlatformError;

/// One application that can be uninstalled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallEntry {
    /// A stable id of the application, so the interface can hold on to it.
    pub id: String,
    pub name: String,
    pub version: String,
    /// Where the application lives.
    pub location: String,
}

/// Lists the applications that can be uninstalled.
pub fn list_applications() -> Result<Vec<UninstallEntry>, PlatformError> {
    list_applications_impl()
}

/// Uninstalls an application by its id.
pub fn uninstall(id: &str) -> Result<(), PlatformError> {
    uninstall_impl(id)
}

/// The bundle identifier of an application bundle, if it has one.
#[cfg(target_os = "macos")]
fn bundle_identifier(path: &std::path::Path) -> Option<String> {
    let value = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    let dictionary = value.as_dictionary()?;
    dictionary
        .get("CFBundleIdentifier")
        .and_then(|value| value.as_string())
        .map(|value| value.to_string())
}

#[cfg(target_os = "macos")]
fn list_applications_impl() -> Result<Vec<UninstallEntry>, PlatformError> {
    let mut entries = Vec::new();
    for path in all_bundles() {
        push_bundle(&path, &mut entries);
    }
    entries.sort_by_key(|entry| entry.name.to_lowercase());
    Ok(entries)
}

#[cfg(target_os = "macos")]
fn all_bundles() -> Vec<std::path::PathBuf> {
    let mut bundles = Vec::new();
    for scope in macos_scopes() {
        collect_bundles(&scope, 2, &mut bundles);
    }
    bundles
}

#[cfg(target_os = "macos")]
fn collect_bundles(
    directory: &std::path::Path,
    depth: u8,
    bundles: &mut Vec<std::path::PathBuf>,
) {
    if depth == 0 {
        return;
    }
    let Ok(children) = std::fs::read_dir(directory) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        if is_bundle(&path) {
            bundles.push(path);
        } else if path.is_dir() {
            collect_bundles(&path, depth - 1, bundles);
        }
    }
}

#[cfg(target_os = "macos")]
fn push_bundle(path: &std::path::Path, entries: &mut Vec<UninstallEntry>) {
    let name = path
        .file_stem()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    if name.is_empty() {
        return;
    }
    let id = bundle_identifier(path).unwrap_or_else(|| path.to_string_lossy().to_string());
    let version = bundle_version(path);
    let location = path
        .parent()
        .map(|value| value.to_string_lossy().to_string())
        .unwrap_or_default();
    if entries.iter().any(|entry| entry.id == id) {
        return;
    }
    entries.push(UninstallEntry {
        id,
        name,
        version,
        location,
    });
}

#[cfg(target_os = "macos")]
fn bundle_version(path: &std::path::Path) -> String {
    let Ok(value) = plist::Value::from_file(path.join("Contents/Info.plist")) else {
        return String::new();
    };
    let Some(dictionary) = value.as_dictionary() else {
        return String::new();
    };
    dictionary
        .get("CFBundleShortVersionString")
        .and_then(|value| value.as_string())
        .map(|value| value.to_string())
        .unwrap_or_default()
}

#[cfg(target_os = "macos")]
fn is_bundle(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("app"))
        .unwrap_or(false)
        && path.is_dir()
}

#[cfg(target_os = "macos")]
fn macos_scopes() -> Vec<std::path::PathBuf> {
    let mut scopes = vec![std::path::PathBuf::from("/Applications")];
    if let Some(home) = std::env::var_os("HOME") {
        scopes.push(std::path::PathBuf::from(home).join("Applications"));
    }
    scopes
}

#[cfg(target_os = "macos")]
fn uninstall_impl(id: &str) -> Result<(), PlatformError> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    // The bundle is found again by its identifier, because the name of an
    // application is not always the name of its bundle.
    let bundle = bundle_path_of(id)
        .ok_or_else(|| PlatformError::OpenFailed(format!("the application {id} is gone")))?;
    if is_the_running_application(&bundle) {
        return Err(PlatformError::OpenFailed(
            "the running application cannot be uninstalled".to_string(),
        ));
    }

    let url = NSURL::fileURLWithPath(&NSString::from_str(&bundle.to_string_lossy()));
    let mut resulting: Option<objc2::rc::Retained<NSURL>> = None;
    let moved = NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting));
    if moved.is_ok() {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(format!("trash {id}")))
    }
}

/// Whether the running launcher lives inside an application bundle.
#[cfg(target_os = "macos")]
fn is_the_running_application(bundle: &std::path::Path) -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    executable.starts_with(bundle)
}

/// The bundle of an application, found again by its identifier.
#[cfg(target_os = "macos")]
fn bundle_path_of(id: &str) -> Option<std::path::PathBuf> {
    // An application without a bundle identifier is named by its path, so
    // both are looked for.
    all_bundles().into_iter().find(|path| {
        bundle_identifier(path).as_deref() == Some(id) || path.to_string_lossy() == id
    })
}

#[cfg(target_os = "windows")]
fn list_applications_impl() -> Result<Vec<UninstallEntry>, PlatformError> {
    Ok(crate::windows_uninstall::list_installed_applications())
}

#[cfg(target_os = "windows")]
fn uninstall_impl(id: &str) -> Result<(), PlatformError> {
    crate::windows_uninstall::uninstall_application(id)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn list_applications_impl() -> Result<Vec<UninstallEntry>, PlatformError> {
    Err(PlatformError::Unsupported("uninstall.list".to_string()))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn uninstall_impl(_id: &str) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported("uninstall.run".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_application_is_refused() {
        assert!(uninstall("com.example.nothing").is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_applications_of_this_machine_can_be_listed() {
        let entries = list_applications().expect("the applications can be listed");
        assert!(!entries.is_empty(), "no application was found");
        for entry in entries {
            assert!(!entry.name.is_empty());
            assert!(!entry.id.is_empty());
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn every_listed_application_is_found_again_by_its_id() {
        let entries = list_applications().expect("the applications can be listed");
        for entry in entries {
            assert!(
                bundle_path_of(&entry.id).is_some(),
                "the application {} cannot be found again",
                entry.id
            );
        }
    }
}
