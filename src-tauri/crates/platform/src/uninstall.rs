//! Cross-platform uninstalling of applications.
//!
//! macOS asks a running copy of the target application to quit, waits for it
//! to exit, then moves the bundle to the Trash so a mistake can still be
//! undone. Windows runs the uninstaller the installer registered, which is
//! the only way to remove a program cleanly — the files of an MSI package
//! belong to Windows Installer, not to us.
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

/// Resolve only an unambiguous installation. Display names are not identities.
pub fn match_installation<'a>(
    entries: &'a [UninstallEntry],
    path: &str,
) -> Option<&'a UninstallEntry> {
    let mut matches = entries.iter().filter(|entry| {
        if entry.location.is_empty() {
            return false;
        }
        let location = std::path::Path::new(&entry.location);
        if cfg!(target_os = "windows") {
            std::path::Path::new(path)
                .parent()
                .is_some_and(|parent| parent == location)
        } else {
            location == std::path::Path::new(path)
        }
    });
    let entry = matches.next()?;
    matches.next().is_none().then_some(entry)
}

/// What the platform could prove when the uninstall request returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UninstallOutcome {
    /// True only when the application was confirmed gone from its install path.
    pub verified: bool,
}

/// Lists the applications that can be uninstalled.
pub fn list_applications() -> Result<Vec<UninstallEntry>, PlatformError> {
    list_applications_impl()
}

/// Uninstalls an application by its id.
pub fn uninstall(id: &str) -> Result<UninstallOutcome, PlatformError> {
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
fn collect_bundles(directory: &std::path::Path, depth: u8, bundles: &mut Vec<std::path::PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(children) = std::fs::read_dir(directory) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        if !child.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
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
    let Some(id) = bundle_identity(path) else {
        return;
    };
    let version = bundle_version(path);
    let location = path.to_string_lossy().into_owned();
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
fn uninstall_impl(id: &str) -> Result<UninstallOutcome, PlatformError> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    use std::time::Duration;

    const QUIT_TIMEOUT: Duration = Duration::from_secs(3);
    const QUIT_POLL_INTERVAL: Duration = Duration::from_millis(50);

    // The bundle is found again by its identifier, because the name of an
    // application is not always the name of its bundle.
    let bundle = bundle_path_of(id)
        .ok_or_else(|| PlatformError::OpenFailed(format!("the application {id} is gone")))?;
    if is_the_running_application(&bundle) {
        return Err(PlatformError::OpenFailed(
            "the running application cannot be uninstalled".to_string(),
        ));
    }
    terminate_running_bundle(&bundle, QUIT_TIMEOUT, QUIT_POLL_INTERVAL)?;

    if bundle_identity(&bundle).as_deref() != Some(id) {
        return Err(PlatformError::OpenFailed(
            "error.uninstall.ambiguous".into(),
        ));
    }
    let moved = autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&bundle.to_string_lossy()));
        let mut resulting: Option<objc2::rc::Retained<NSURL>> = None;
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting))
            .is_ok()
    });
    if moved && !bundle.exists() {
        if let Some(parent) = bundle.parent() {
            autoreleasepool(|_| {
                NSWorkspace::sharedWorkspace()
                    .noteFileSystemChanged_(&NSString::from_str(&parent.to_string_lossy()));
            });
        }
        Ok(UninstallOutcome { verified: true })
    } else {
        Err(PlatformError::LaunchFailed(format!("trash {id}")))
    }
}

#[cfg(target_os = "macos")]
fn terminate_running_bundle(
    bundle: &std::path::Path,
    timeout: std::time::Duration,
    poll_interval: std::time::Duration,
) -> Result<(), PlatformError> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use std::time::Instant;

    let terminate_matching = || {
        autoreleasepool(|_| {
            let applications = NSWorkspace::sharedWorkspace().runningApplications();
            for application in applications.iter() {
                if !running_app_is_bundle(&application, bundle) || application.isTerminated() {
                    continue;
                }
                let _ = application.terminate();
            }
        })
    };
    terminate_matching();

    let deadline = Instant::now() + timeout;
    loop {
        let any_running = autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .runningApplications()
                .iter()
                .any(|application| {
                    running_app_is_bundle(&application, bundle) && !application.isTerminated()
                })
        });
        if !any_running {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(PlatformError::ApplicationStillRunning(
                bundle.to_string_lossy().into_owned(),
            ));
        }
        std::thread::sleep(poll_interval);
    }
}

#[cfg(target_os = "macos")]
fn running_app_is_bundle(
    application: &objc2_app_kit::NSRunningApplication,
    bundle: &std::path::Path,
) -> bool {
    application
        .bundleURL()
        .and_then(|url| url.path())
        .map(|path| bundle_paths_match(std::path::Path::new(&path.to_string()), bundle))
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn bundle_paths_match(running: &std::path::Path, target: &std::path::Path) -> bool {
    if running == target {
        return true;
    }
    matches!(
        (running.canonicalize(), target.canonicalize()),
        (Ok(running), Ok(target)) if running == target
    )
}

/// Whether the running launcher lives inside an application bundle.
#[cfg(target_os = "macos")]
fn is_the_running_application(bundle: &std::path::Path) -> bool {
    let Ok(executable) = std::env::current_exe() else {
        return false;
    };
    executable.starts_with(bundle)
}

#[cfg(target_os = "macos")]
fn bundle_identity(path: &std::path::Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_dir() || is_the_running_application(path) {
        return None;
    }
    Some(format!(
        "{}:{}:{}:{}:{}",
        meta.dev(),
        meta.ino(),
        bundle_identifier(path).unwrap_or_default(),
        bundle_version(path),
        path.to_str()?
    ))
}

#[cfg(target_os = "macos")]
fn bundle_path_of(id: &str) -> Option<std::path::PathBuf> {
    all_bundles()
        .into_iter()
        .find(|path| bundle_identity(path).as_deref() == Some(id))
}

#[cfg(target_os = "windows")]
fn list_applications_impl() -> Result<Vec<UninstallEntry>, PlatformError> {
    Ok(crate::windows_uninstall::list_installed_applications())
}

#[cfg(target_os = "windows")]
fn uninstall_impl(id: &str) -> Result<UninstallOutcome, PlatformError> {
    crate::windows_uninstall::uninstall_application(id)
        .map(|_| UninstallOutcome { verified: false })
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn list_applications_impl() -> Result<Vec<UninstallEntry>, PlatformError> {
    Err(PlatformError::Unsupported("uninstall.list".to_string()))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn uninstall_impl(_id: &str) -> Result<UninstallOutcome, PlatformError> {
    Err(PlatformError::Unsupported("uninstall.run".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_or_moved_installations_are_not_targets() {
        let row = UninstallEntry {
            name: "Demo".into(),
            location: "/A/Demo.app".into(),
            id: "first".into(),
            version: String::new(),
        };
        let path = if cfg!(windows) {
            "/A/Demo.app/demo.exe"
        } else {
            "/A/Demo.app"
        };
        assert!(match_installation(std::slice::from_ref(&row), path).is_some());
        assert!(match_installation(std::slice::from_ref(&row), "/B/Demo.app").is_none());
        assert!(match_installation(&[row.clone(), row], path).is_none());
    }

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

    #[cfg(target_os = "macos")]
    #[test]
    fn only_the_exact_running_bundle_is_selected_for_termination() {
        use std::path::Path;

        assert!(bundle_paths_match(
            Path::new("/Applications/Demo.app"),
            Path::new("/Applications/Demo.app"),
        ));
        assert!(!bundle_paths_match(
            Path::new("/Applications/Demo.app"),
            Path::new("/Applications/Demo Copy.app"),
        ));
        assert!(!bundle_paths_match(
            Path::new("/Applications/Demo.app/Contents/MacOS/Demo"),
            Path::new("/Applications/Demo.app"),
        ));
    }
}
