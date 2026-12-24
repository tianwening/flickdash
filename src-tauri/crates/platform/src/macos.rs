use std::collections::HashSet;
use std::path::{Path, PathBuf};

use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSScreen, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSBundle, NSString, NSURL};

use crate::{AppEntry, FrontmostApp, PlatformError};

const MAX_SCOPE_DEPTH: usize = 1;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayIsInMirrorSet(display: u32) -> u32;
    fn CGDisplayIsMain(display: u32) -> u32;
}

pub fn preview_builtin(pointer: *mut core::ffi::c_void) -> Result<(), String> {
    let dry_run = std::env::var_os("FLICKDASH_PREVIEW_SHOW").is_none();
    let thread = MainThreadMarker::new().ok_or("preview requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let (screen, name) = builtin_screen(thread, "flickdash preview:")?;
    let (x, y, width, height) = center_on_screen(&window, &screen)?;
    eprintln!(
        "flickdash preview: {width:.0}x{height:.0} at ({x:.0}, {y:.0}) on \"{name}\" (show={})",
        !dry_run
    );
    if dry_run {
        return Ok(());
    }
    window.orderFrontRegardless();
    Ok(())
}

/// Places the window on the built-in display without showing it. Used before a
/// regular show so a test panel can never land on the main display.
pub fn place_on_builtin(pointer: *mut core::ffi::c_void) -> Result<(f64, f64, f64, f64), String> {
    let thread = MainThreadMarker::new().ok_or("placement requires main thread")?;
    let window = window_for_pointer(thread, pointer)?;
    let (screen, name) = builtin_screen(thread, "flickdash:")?;
    let (x, y, width, height) = center_on_screen(&window, &screen)?;
    eprintln!("flickdash: target screen \"{name}\" bounds ({x:.0}, {y:.0}) {width:.0}x{height:.0}");
    Ok((x, y, width, height))
}

fn window_for_pointer(
    thread: MainThreadMarker,
    pointer: *mut core::ffi::c_void,
) -> Result<Retained<NSWindow>, String> {
    NSApplication::sharedApplication(thread)
        .windows()
        .iter()
        .find(|candidate| Retained::as_ptr(candidate).cast::<core::ffi::c_void>() == pointer)
        .ok_or_else(|| "missing native window".to_string())
}

fn builtin_screen(
    thread: MainThreadMarker,
    log_prefix: &str,
) -> Result<(Retained<NSScreen>, String), String> {
    use objc2_foundation::NSNumber;

    let key = NSString::from_str("NSScreenNumber");
    for screen in NSScreen::screens(thread).iter() {
        let name = screen.localizedName().to_string();
        let Some(number) = screen.deviceDescription().objectForKey(&key) else {
            continue;
        };
        let Some(display) = number
            .downcast_ref::<NSNumber>()
            .map(|value| value.unsignedIntValue())
        else {
            continue;
        };
        eprintln!(
            "{log_prefix} screen \"{name}\" id={display} builtin={} main={} mirror={} frame={:?} visible={:?}",
            unsafe { CGDisplayIsBuiltin(display) },
            unsafe { CGDisplayIsMain(display) },
            unsafe { CGDisplayIsInMirrorSet(display) },
            screen.frame(),
            screen.visibleFrame(),
        );
        if unsafe {
            CGDisplayIsBuiltin(display) == 0
                || CGDisplayIsInMirrorSet(display) != 0
                || CGDisplayIsMain(display) != 0
        } {
            continue;
        }
        // `CGDisplayIsBuiltin` alone is not enough: an external panel can be
        // reported as built-in on virtualised setups, which put the preview on
        // the main display. Require the screen name to confirm it as well.
        if !looks_builtin(&name) {
            return Err(format!(
                "refusing placement: \"{name}\" is not recognisable as the built-in display"
            ));
        }
        return Ok((screen.clone(), name));
    }
    Err("no separate non-primary built-in display".into())
}

fn center_on_screen(window: &NSWindow, screen: &NSScreen) -> Result<(f64, f64, f64, f64), String> {
    use objc2_foundation::NSPoint;

    let area = screen.visibleFrame();
    let size = window.frame().size;
    if size.width > area.size.width || size.height > area.size.height {
        return Err("built-in display too small".into());
    }
    let target = NSPoint::new(
        area.origin.x + (area.size.width - size.width) / 2.0,
        area.origin.y + (area.size.height - size.height) / 2.0,
    );
    window.setFrameOrigin(target);
    let actual = window.frame();
    if actual.origin.x < area.origin.x
        || actual.origin.y < area.origin.y
        || actual.origin.x + actual.size.width > area.origin.x + area.size.width
        || actual.origin.y + actual.size.height > area.origin.y + area.size.height
    {
        return Err("panel placement failed".into());
    }
    Ok((
        actual.origin.x,
        actual.origin.y,
        actual.size.width,
        actual.size.height,
    ))
}

/// Recognises the built-in panel by the name macOS reports for it, in both the
/// English and the localised system languages.
fn looks_builtin(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("built-in")
        || lower.contains("built in")
        || name.contains("内建")
        || name.contains("内置")
        || lower.contains("color lcd")
        || lower.contains("liquid retina")
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: *const core::ffi::c_void);
    fn dlopen(filename: *const core::ffi::c_char, flags: i32) -> *mut core::ffi::c_void;
    fn dlsym(
        handle: *mut core::ffi::c_void,
        symbol: *const core::ffi::c_char,
    ) -> *mut core::ffi::c_void;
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

pub fn should_dismiss_on_blur(own_id: &str) -> bool {
    autoreleasepool(|_| {
        let buttons = objc2_app_kit::NSEvent::pressedMouseButtons();
        if buttons != 0 {
            return true;
        }
        let Some(application) = NSWorkspace::sharedWorkspace().frontmostApplication() else {
            return false;
        };
        if let Some(bundle_id) = application.bundleIdentifier() {
            if bundle_id.to_string() == own_id {
                return false;
            }
        }
        application.activationPolicy() == objc2_app_kit::NSApplicationActivationPolicy::Regular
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

/// Stops macOS from terminating the process while it looks idle.
///
/// A launcher hides its only window and then sits in the background waiting
/// for the global shortcut. With sudden termination enabled the system may
/// kill such a process silently — no crash report, no `ExitRequested`, just a
/// launcher that stops responding to its hotkey until it is started again.
pub fn disable_sudden_termination() {
    use objc2_foundation::NSProcessInfo;
    NSProcessInfo::processInfo().disableSuddenTermination();
}

fn is_app_bundle(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("app"))
        .unwrap_or(false)
        && path.is_dir()
}

fn is_preference_pane(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("prefPane"))
        .unwrap_or(false)
        && path.is_dir()
}

fn preference_pane_scopes() -> Vec<PathBuf> {
    let mut scopes = vec![
        PathBuf::from("/System/Library/PreferencePanes"),
        PathBuf::from("/Library/PreferencePanes"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        scopes.push(PathBuf::from(home).join("Library/PreferencePanes"));
    }
    scopes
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

fn choose_lproj(directories: &[String], languages: &[String]) -> Option<String> {
    let mut available = std::collections::BTreeMap::new();
    for directory in directories {
        let Some(tag) = directory.strip_suffix(".lproj") else {
            continue;
        };
        available.insert(tag.replace('_', "-").to_ascii_lowercase(), directory);
    }
    for language in languages {
        let tag = language.replace('_', "-").to_ascii_lowercase();
        if let Some(directory) = available.get(&tag) {
            return Some((*directory).clone());
        }
        let parts: Vec<_> = tag.split('-').collect();
        let aliases: &[&str] = match parts.as_slice() {
            ["zh", "hans" | "cn" | "sg", ..] => &["zh-hans", "zh-cn"],
            ["zh", "hant", "hk", ..] | ["zh", "hk" | "mo", ..] => &["zh-hant", "zh-hk", "zh-tw"],
            ["zh", "hant" | "tw", ..] => &["zh-hant", "zh-tw", "zh-hk"],
            _ => &[],
        };
        for alias in aliases {
            if let Some(directory) = available.get(*alias) {
                return Some((*directory).clone());
            }
        }
        let mut parent = tag.as_str();
        while let Some((shorter, _)) = parent.rsplit_once('-') {
            if let Some(directory) = available.get(shorter) {
                return Some((*directory).clone());
            }
            parent = shorter;
        }
    }
    available
        .get("base")
        .or_else(|| available.get("en"))
        .cloned()
        .cloned()
}

const NAME_KEYS: [&str; 2] = ["CFBundleDisplayName", "CFBundleName"];

fn strings_names(path: &Path) -> Vec<String> {
    use objc2_foundation::{
        NSData, NSDictionary, NSPropertyListMutabilityOptions, NSPropertyListSerialization,
    };

    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    autoreleasepool(|_| {
        let data = NSData::with_bytes(&bytes);
        let Ok(value) = (unsafe {
            NSPropertyListSerialization::propertyListWithData_options_format_error(
                &data,
                NSPropertyListMutabilityOptions::empty(),
                std::ptr::null_mut(),
            )
        }) else {
            return Vec::new();
        };
        let Some(dictionary) = value.downcast_ref::<NSDictionary>() else {
            return Vec::new();
        };
        NAME_KEYS
            .into_iter()
            .filter_map(|key| {
                let value = dictionary.objectForKey(&NSString::from_str(key))?;
                Some(value.downcast_ref::<NSString>()?.to_string())
            })
            .collect()
    })
}

fn localized_names(path: &Path, languages: &[String]) -> Vec<String> {
    let resources = path.join("Contents/Resources");
    let mut directories: Vec<_> = std::fs::read_dir(&resources)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".lproj"))
        .collect();
    let table = plist::Value::from_file(resources.join("InfoPlist.loctable"))
        .ok()
        .and_then(plist::Value::into_dictionary);
    if let Some(table) = &table {
        directories.extend(
            table
                .keys()
                .filter(|tag| !tag.contains('/'))
                .map(|tag| format!("{tag}.lproj")),
        );
    }
    directories.sort();
    directories.dedup();
    while let Some(directory) = choose_lproj(&directories, languages) {
        let tag = directory.trim_end_matches(".lproj");
        let mut names = strings_names(&resources.join(&directory).join("InfoPlist.strings"));
        if let Some(dict) = table
            .as_ref()
            .and_then(|table| table.get(tag))
            .and_then(plist::Value::as_dictionary)
        {
            names.extend(NAME_KEYS.iter().filter_map(|key| string_field(dict, key)));
        }
        names = names
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        if !names.is_empty() {
            if tag
                .split(['-', '_'])
                .next()
                .is_some_and(|code| code.eq_ignore_ascii_case("en"))
            {
                return Vec::new();
            }
            return names;
        }
        directories.retain(|name| name != &directory);
    }
    Vec::new()
}

fn app_entry(path: &Path, languages: &[String], localized: Option<String>) -> Option<AppEntry> {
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
    let title = localized
        .clone()
        .or_else(|| display_name.clone())
        .unwrap_or_else(|| fallback_title.clone());
    let mut keywords = Vec::new();
    for candidate in [localized, display_name, Some(fallback_title)]
        .into_iter()
        .flatten()
        .chain(localized_names(path, languages))
    {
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
            .and_then(|value| {
                value
                    .downcast_ref::<NSString>()
                    .map(|value| value.to_string())
            });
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
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    })
}

fn launch_services_name(path: &str) -> Option<String> {
    let function = localized_name_fn()?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        let mut out: *const core::ffi::c_void = std::ptr::null();
        let status = unsafe { function(Retained::as_ptr(&url) as *const _, 1, &mut out) };
        if status != 0 || out.is_null() {
            return None;
        }
        let name = unsafe {
            let object = &*(out as *const AnyObject);
            let text = object.downcast_ref::<NSString>()?.to_string();
            CFRelease(out);
            text
        };
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    })
}

fn collect_directory(
    directory: &Path,
    languages: &[String],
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
                if let Some(entry) = app_entry(&path, languages, localized_display_name(&path)) {
                    entries.push(entry);
                }
            }
            continue;
        }
        if depth < MAX_SCOPE_DEPTH && path.is_dir() && !path.is_symlink() {
            collect_directory(&path, languages, depth + 1, entries, seen);
        }
    }
}

pub fn scan_applications() -> Vec<AppEntry> {
    scan_applications_with_options(false)
}

pub fn scan_applications_with_options(include_system_settings: bool) -> Vec<AppEntry> {
    let languages: Vec<_> = objc2_foundation::NSLocale::preferredLanguages()
        .iter()
        .map(|language| language.to_string())
        .collect();
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for scope in default_search_scopes() {
        if is_app_bundle(&scope) {
            if seen.insert(scope.clone()) {
                if let Some(entry) = app_entry(&scope, &languages, localized_display_name(&scope)) {
                    entries.push(entry);
                }
            }
            continue;
        }
        collect_directory(&scope, &languages, 0, &mut entries, &mut seen);
    }
    if include_system_settings {
        for scope in preference_pane_scopes() {
            let Ok(children) = std::fs::read_dir(&scope) else {
                continue;
            };
            for child in children.flatten() {
                let path = child.path();
                if is_preference_pane(&path) && seen.insert(path.clone()) {
                    if let Some(entry) =
                        app_entry(&path, &languages, localized_display_name(&path))
                    {
                        entries.push(entry);
                    }
                }
            }
        }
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

pub fn activate_self() -> Result<(), PlatformError> {
    let mtm = MainThreadMarker::new()
        .ok_or_else(|| PlatformError::Unsupported("must run on the main thread".into()))?;
    autoreleasepool(|_| {
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm).activateIgnoringOtherApps(true);
        Ok(())
    })
}


/// The edge length of a rendered icon in pixels.
///
/// The list shows the icons at 30 points. Rendering the full size image of
/// every application would use far more memory than the panel needs, so the
/// image is scaled down before it is encoded.
pub const ICON_SIZE: f64 = 64.0;

/// Renders the application icon as PNG bytes. The web view cannot load
/// `file://` URLs, so the caller turns this into a data URL.
pub fn application_icon(path: &str) -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSCompositingOperation, NSImage};
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};

    autoreleasepool(|_| {
        let workspace = NSWorkspace::sharedWorkspace();
        let source = workspace.iconForFile(&NSString::from_str(path));
        // Draw the icon into a canvas of the size the list shows. Changing
        // the logical size of the image would leave the pixels at the
        // original resolution, which is far more than the panel needs.
        let size = NSSize::new(ICON_SIZE, ICON_SIZE);
        let canvas = NSImage::initWithSize(NSImage::alloc(), size);
        #[allow(deprecated)]
        {
            canvas.lockFocus();
            source.drawInRect_fromRect_operation_fraction(
                NSRect::new(NSPoint::new(0.0, 0.0), size),
                NSRect::new(NSPoint::new(0.0, 0.0), source.size()),
                NSCompositingOperation::SourceOver,
                1.0,
            );
            canvas.unlockFocus();
        }
        let tiff = canvas.TIFFRepresentation()?;
        let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
        let properties = NSDictionary::new();
        let data = unsafe {
            bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
        }?;
        Some(data.to_vec())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let root = tempfile::tempdir_in(target).unwrap().keep();
        let path = root.join("Notes.app");
        std::fs::create_dir_all(path.join("Contents")).unwrap();
        let mut info = plist::Dictionary::new();
        info.insert("CFBundleName".into(), "Notes".into());
        plist::Value::Dictionary(info)
            .to_file_xml(path.join("Contents/Info.plist"))
            .unwrap();
        path
    }

    #[test]
    fn chooses_language_before_base_and_english() {
        let choices = ["en.lproj", "Base.lproj", "zh-Hans.lproj", "fr.lproj"].map(String::from);
        let preferences = ["zh-Hans-CN", "fr"].map(String::from);
        assert_eq!(
            choose_lproj(&choices, &preferences),
            Some(choices[2].clone())
        );
        assert_eq!(
            choose_lproj(&choices[3..], &preferences),
            Some(choices[3].clone())
        );
        assert_eq!(choose_lproj(&choices, &[]), Some(choices[1].clone()));
        assert_eq!(choose_lproj(&choices[..1], &[]), Some(choices[0].clone()));
        assert_eq!(choose_lproj(&choices[2..], &[]), None);
    }

    #[test]
    fn matches_chinese_regions_and_scripts() {
        let choices = ["zh_CN.lproj", "zh_TW.lproj", "zh_HK.lproj"].map(String::from);
        for (language, index) in [("zh-Hans-CN", 0), ("zh-Hant", 1), ("zh-Hant-HK", 2)] {
            assert_eq!(
                choose_lproj(&choices, &[language.into()]),
                Some(choices[index].clone())
            );
        }
    }

    #[test]
    fn adds_both_strings_names_without_changing_title() {
        let path = fixture();
        let directory = path.join("Contents/Resources/zh-Hans.lproj");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(
            directory.join("InfoPlist.strings"),
            r#""CFBundleDisplayName" = "备忘录"; "CFBundleName" = "便签";"#,
        )
        .unwrap();
        let entry = app_entry(&path, &["zh-Hans-CN".into()], None).unwrap();
        assert_eq!(entry.title, "Notes");
        assert_eq!(entry.keywords, ["备忘录", "便签"]);
    }

    #[test]
    fn missing_resources_preserve_existing_keywords() {
        let entry = app_entry(&fixture(), &["zh".into()], Some("Original".into())).unwrap();
        assert_eq!(entry.title, "Original");
        assert_eq!(entry.keywords, ["Notes"]);
    }

    #[test]
    fn reads_compiled_localizations_once_per_name() {
        let path = fixture();
        let resources = path.join("Contents/Resources");
        std::fs::create_dir_all(resources.join("zh_CN.lproj")).unwrap();
        let mut names = plist::Dictionary::new();
        for key in NAME_KEYS {
            names.insert(key.into(), "备忘录".into());
        }
        let mut table = plist::Dictionary::new();
        table.insert("zh_CN".into(), names.into());
        plist::Value::Dictionary(table)
            .to_file_binary(resources.join("InfoPlist.loctable"))
            .unwrap();
        let entry = app_entry(&path, &["zh-Hans-CN".into()], None).unwrap();
        assert_eq!(entry.keywords, ["备忘录"]);
    }

    #[test]
    fn reads_localized_display_name() {
        let path = Path::new("/System/Applications/Notes.app");
        if !path.exists() {
            return;
        }
        let name = localized_display_name(path).expect("localized display name");
        assert!(!name.is_empty(), "localized name should not be empty");
    }

    #[test]
    fn recognises_builtin_screen_names() {
        assert!(looks_builtin("Built-in Retina Display"));
        assert!(looks_builtin("内建显示器"));
        assert!(looks_builtin("Liquid Retina XDR Display"));
        assert!(!looks_builtin("DELL U2720QM"));
        assert!(!looks_builtin("LG HDR 4K"));
    }

    #[test]
    fn renders_a_small_png_icon() {
        let path = "/System/Applications/Calculator.app";
        if !Path::new(path).exists() {
            return;
        }
        let bytes = application_icon(path).expect("icon bytes");
        assert!(bytes.len() > 100, "icon should not be empty");
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
        );
        // Width and height are the first two 32 bit big endian fields of the
        // IHDR chunk.
        let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        assert!(width <= 256 && height <= 256, "icon is {width}x{height}");
        println!("icon png: {width}x{height}, {} bytes", bytes.len());
    }
}
