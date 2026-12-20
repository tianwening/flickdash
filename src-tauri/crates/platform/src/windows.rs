use std::collections::HashSet;
use std::path::{Path, PathBuf};

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOWNORMAL,
};

use crate::{AppEntry, FrontmostApp, PlatformError};

const MAX_SCOPE_DEPTH: usize = 3;

pub fn default_search_scopes() -> Vec<PathBuf> {
    let mut scopes = Vec::new();
    if let Some(program_data) = std::env::var_os("ProgramData") {
        scopes.push(PathBuf::from(program_data).join("Microsoft/Windows/Start Menu/Programs"));
    }
    if let Some(app_data) = std::env::var_os("APPDATA") {
        scopes.push(PathBuf::from(app_data).join("Microsoft/Windows/Start Menu/Programs"));
    }
    scopes
}

fn is_shortcut(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false)
}

fn collect_directory(
    directory: &Path,
    depth: usize,
    entries: &mut Vec<AppEntry>,
    seen: &mut HashSet<PathBuf>,
) {
    if depth > MAX_SCOPE_DEPTH {
        return;
    }
    let Ok(children) = std::fs::read_dir(directory) else {
        return;
    };
    for child in children.flatten() {
        let path = child.path();
        if path.is_dir() {
            collect_directory(&path, depth + 1, entries, seen);
            continue;
        }
        if !is_shortcut(&path) || !seen.insert(path.clone()) {
            continue;
        }
        let Some(title) = path.file_stem().map(|value| value.to_string_lossy().to_string()) else {
            continue;
        };
        entries.push(AppEntry {
            path: path.to_string_lossy().to_string(),
            bundle_id: None,
            title,
            version: None,
            keywords: Vec::new(),
        });
    }
}

pub fn scan_applications() -> Vec<AppEntry> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for scope in default_search_scopes() {
        collect_directory(&scope, 0, &mut entries, &mut seen);
    }
    entries
}

fn shell_execute(target: &str) -> Result<(), PlatformError> {
    let operation = HSTRING::from("open");
    let file = HSTRING::from(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR::from_raw(operation.as_ptr()),
            PCWSTR::from_raw(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err(PlatformError::LaunchFailed(target.to_string()))
    }
}

pub fn launch_application(path: &str) -> Result<(), PlatformError> {
    shell_execute(path)
}

pub fn open_target(target: &str) -> Result<(), PlatformError> {
    shell_execute(target)
}

pub fn frontmost_application() -> Option<FrontmostApp> {
    let window = unsafe { GetForegroundWindow() };
    if window.0.is_null() {
        return None;
    }
    Some(FrontmostApp {
        id: (window.0 as usize).to_string(),
        name: String::new(),
    })
}

pub fn activate_application(id: &str) -> Result<(), PlatformError> {
    let handle: usize = id
        .parse()
        .map_err(|_| PlatformError::ApplicationNotRunning(id.to_string()))?;
    let window = HWND(handle as *mut core::ffi::c_void);
    unsafe {
        let _ = ShowWindow(window, SW_RESTORE);
        if SetForegroundWindow(window).as_bool() {
            Ok(())
        } else {
            Err(PlatformError::LaunchFailed(id.to_string()))
        }
    }
}

pub fn activate_self() -> Result<(), PlatformError> {
    Ok(())
}

pub fn application_icon(_path: &str) -> Option<Vec<u8>> {
    None
}
