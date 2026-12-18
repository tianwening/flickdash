use std::collections::HashSet;
use std::path::{Path, PathBuf};

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSApplicationActivationOptions, NSWorkspace};
use objc2_foundation::{NSString, NSURL};

use crate::{AppEntry, FrontmostApp, PlatformError};

const MAX_SCOPE_DEPTH: usize = 1;

pub fn default_search_scopes() -> Vec<PathBuf> {
    let mut scopes = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from("/System/Library/CoreServices/Applications"),
        PathBuf::from("/System/Library/CoreServices/Finder.app"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        scopes.push(PathBuf::from(home).join("Applications"));
    }
    scopes
}

fn is_app_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("app"))
        .unwrap_or(false)
        && path.is_dir()
}

fn info_dictionary(path: &Path) -> Option<plist::Dictionary> {
    let value = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
    value.into_dictionary()
}

fn string_field(dictionary: &plist::Dictionary, key: &str) -> Option<String> {
    dictionary
        .get(key)
        .and_then(|value| value.as_string())
        .map(|value| value.to_string())
}

fn app_entry(path: &Path) -> Option<AppEntry> {
    let dictionary = info_dictionary(path);
    let fallback_title = path.file_stem()?.to_string_lossy().to_string();
    let title = dictionary
        .as_ref()
        .and_then(|value| string_field(value, "CFBundleDisplayName"))
        .or_else(|| {
            dictionary
                .as_ref()
                .and_then(|value| string_field(value, "CFBundleName"))
        })
        .unwrap_or(fallback_title);
    Some(AppEntry {
        path: path.to_string_lossy().to_string(),
        bundle_id: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleIdentifier")),
        title,
        version: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleShortVersionString")),
    })
}

fn collect_directory(
    directory: &Path,
    depth: usize,
    entries: &mut Vec<AppEntry>,
    seen: &mut HashSet<PathBuf>,
) {
    let Ok(children) = std::fs::read_dir(directory) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        if is_app_bundle(&path) {
            if seen.insert(path.clone()) {
                if let Some(entry) = app_entry(&path) {
                    entries.push(entry);
                }
            }
            continue;
        }
        if depth < MAX_SCOPE_DEPTH && path.is_dir() && !path.is_symlink() {
            collect_directory(&path, depth + 1, entries, seen);
        }
    }
}

pub fn scan_applications() -> Vec<AppEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for scope in default_search_scopes() {
        if is_app_bundle(&scope) {
            if seen.insert(scope.clone()) {
                if let Some(entry) = app_entry(&scope) {
                    entries.push(entry);
                }
            }
            continue;
        }
        collect_directory(&scope, 0, &mut entries, &mut seen);
    }
    entries
}

fn open_url(url: &NSURL, description: &str) -> Result<(), PlatformError> {
    let opened = autoreleasepool(|_| NSWorkspace::sharedWorkspace().openURL(url));
    if opened {
        Ok(())
    } else {
        Err(PlatformError::OpenFailed(description.to_string()))
    }
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        open_url(&url, path)
    })
}

pub fn open_target(target: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let string = NSString::from_str(target);
        let url = match NSURL::URLWithString(&string) {
            Some(url) if url.scheme().is_some() => url,
            _ => NSURL::fileURLWithPath(&string),
        };
        open_url(&url, target)
    })
}

pub fn frontmost_application() -> Option<FrontmostApp> {
    autoreleasepool(|_| {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication()?;
        let id = application.bundleIdentifier()?.to_string();
        let name = application
            .localizedName()
            .map(|value| value.to_string())
            .unwrap_or_default();
        Some(FrontmostApp { id, name })
    })
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    autoreleasepool(|_| {
        let applications = NSWorkspace::sharedWorkspace().runningApplications();
        for application in applications.iter() {
            let matches = application
                .bundleIdentifier()
                .map(|value| value.to_string() == id)
                .unwrap_or(false);
            if matches {
                let activated = application
                    .activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
                return if activated {
                    Ok(())
                } else {
                    Err(PlatformError::LaunchFailed(id.to_string()))
                };
            }
        }
        Err(PlatformError::ApplicationNotRunning(id.to_string()))
    })
}
