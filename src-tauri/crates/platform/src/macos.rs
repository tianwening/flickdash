use std::collections::HashSet;
use std::path::{Path, PathBuf};

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSApplicationActivationOptions, NSWorkspace};
use objc2_foundation::{NSBundle, NSString, NSURL};

use crate::{AppEntry, FrontmostApp, PlatformError};

const MAX_SCOPE_DEPTH: usize = 1;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const core::ffi::c_void);
    fn dlopen(filename: *const core::ffi::c_char, flags: i32) -> *mut core::ffi::c_void;
    fn dlsym(handle: *mut core::ffi::c_void, symbol: *const core::ffi::c_char) -> *mut core::ffi::c_void;
}

type LocalizedNameFn = unsafe extern "C" fn(
    url: *const core::ffi::c_void,
    in_display_name: u8,
    out_name: *mut *const core::ffi::c_void,
) -> i32;

fn localized_name_fn() -> Option<LocalizedNameFn> {
    use std::sync::OnceLock;
    static FUNCTION: OnceLock<Option<LocalizedNameFn>> = OnceLock::new();
    *FUNCTION.get_or_init(|| unsafe {
        let library = std::ffi::CString::new(
            "/System/Library/Frameworks/CoreServices.framework/CoreServices",
        )
        .ok()?;
        let handle = dlopen(library.as_ptr(), 1);
        if handle.is_null() {
            return None;
        }
        let symbol = std::ffi::CString::new("LSCopyLocalizedNameForURL").ok()?;
        let address = dlsym(handle, symbol.as_ptr());
        if address.is_null() {
            return None;
        }
        Some(std::mem::transmute::<*mut core::ffi::c_void, LocalizedNameFn>(address))
    })
}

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
    let display_name = dictionary
        .as_ref()
        .and_then(|value| string_field(value, "CFBundleDisplayName"))
        .or_else(|| {
            dictionary
                .as_ref()
                .and_then(|value| string_field(value, "CFBundleName"))
        });
    let localized = localized_display_name(path);
    let title = localized
        .clone()
        .or_else(|| display_name.clone())
        .unwrap_or_else(|| fallback_title.clone());
    let mut keywords = Vec::new();
    for candidate in [localized, display_name, Some(fallback_title)].into_iter().flatten() {
        if candidate != title && !keywords.contains(&candidate) {
            keywords.push(candidate);
        }
    }
    Some(AppEntry {
        path: path.to_string_lossy().to_string(),
        bundle_id: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleIdentifier")),
        title,
        version: dictionary
            .as_ref()
            .and_then(|value| string_field(value, "CFBundleShortVersionString")),
        keywords,
    })
}

fn localized_display_name(path: &Path) -> Option<String> {
    let text = path.to_string_lossy().to_string();
    autoreleasepool(|_| {
        if let Some(name) = launch_services_name(&text) {
            return Some(name);
        }
        let bundle_name = NSBundle::bundleWithPath(&NSString::from_str(&text))
            .and_then(|bundle| bundle.localizedInfoDictionary())
            .and_then(|info| info.objectForKey(&NSString::from_str("CFBundleDisplayName")))
            .and_then(|value| value.downcast_ref::<NSString>().map(|value| value.to_string()));
        if let Some(name) = bundle_name {
            if !name.is_empty() {
                return Some(name);
            }
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&text));
        let mut value: Option<Retained<AnyObject>> = None;
        unsafe {
            url.getResourceValue_forKey_error(
                &mut value,
                &NSString::from_str("NSURLLocalizedNameKey"),
            )
        }
        .ok()?;
        let value = value?;
        let name = value.downcast_ref::<NSString>()?.to_string();
        if name.is_empty() { None } else { Some(name) }
    })
}

fn launch_services_name(path: &str) -> Option<String> {
    let function = localized_name_fn()?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let mut out: *const core::ffi::c_void = std::ptr::null();
        let status =
            unsafe { function(Retained::as_ptr(&url) as *const _, 1, &mut out) };
        if status != 0 || out.is_null() {
            return None;
        }
        let name = unsafe {
            let object = &*(out as *const AnyObject);
            let text = object.downcast_ref::<NSString>()?.to_string();
            CFRelease(out);
            text
        };
        if name.is_empty() { None } else { Some(name) }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_localized_display_name() {
        let path = Path::new("/System/Applications/Notes.app");
        if !path.exists() {
            return;
        }
        let name = localized_display_name(path).expect("localized display name");
        assert!(!name.is_empty(), "localized name should not be empty");
    }
}
