//! Platform independent parts of the Windows platform layer.
//!
//! The Win32 calls live in [`crate::windows`], which only exists on
//! Windows. The decisions that can be made without the operating system
//! live here, so they are covered by the same tests on every platform.

//! On a non-Windows build nothing calls into this module, so the unused
//! items are expected and must not fail the build.
#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::lnk::ScannedShortcut;
use crate::paths::is_shortcut_file_name;
use crate::AppEntry;

/// Edge length, in pixels, requested from the shell for an application icon.
/// Must stay equal to [`crate::ICON_SIZE`], which the front end relies on.
pub(crate) const REQUESTED_ICON_SIZE: u32 = 64;

/// Width of the buffer `QueryFullProcessImageNameW` fills in. Windows paths
/// can be up to 32767 characters, but the name shown to users only needs the
/// file name, so a much smaller buffer is enough and a longer path is simply
/// truncated by the API rather than overflowing.
pub(crate) const IMAGE_NAME_BUFFER: usize = 1024;

/// The requested icon size and the size the front end expects are one and
/// the same number, checked at compile time so the two can never drift.
const _: () = assert!(REQUESTED_ICON_SIZE == crate::ICON_SIZE);

/// Turns a scanned shortcut into the entry the front end shows.
///
/// The shortcut's own path is kept, so launching it preserves its working
/// directory, arguments and elevation requirement. Windows shortcuts carry
/// neither a bundle identifier nor a version, so both stay empty.
pub(crate) fn shortcut_to_app_entry(shortcut: ScannedShortcut) -> AppEntry {
    AppEntry {
        path: shortcut.path.to_string_lossy().to_string(),
        bundle_id: None,
        title: shortcut.title,
        version: None,
        keywords: shortcut.keywords,
    }
}

/// Turns a scan result into the entries the front end shows, keeping the
/// order of the scan.
pub(crate) fn shortcuts_to_app_entries(shortcuts: Vec<ScannedShortcut>) -> Vec<AppEntry> {
    shortcuts.into_iter().map(shortcut_to_app_entry).collect()
}

/// The file name part of a path, with either separator accepted.
///
/// A path that ends in a separator has an empty file name, which is never a
/// shortcut, so the caller rejects it.
pub(crate) fn path_file_name(path: &str) -> Option<&str> {
    match path.rfind(['\\', '/']) {
        Some(index) => Some(&path[index + 1..]),
        None => Some(path),
    }
}

/// True when the path names a shortcut file.
///
/// Only the file name matters; the directory may use either separator.
pub(crate) fn is_shortcut_path(path: &str) -> bool {
    match path_file_name(path) {
        Some(name) => is_shortcut_file_name(name),
        None => false,
    }
}

/// The process image name held in a buffer of UTF-16 code units.
///
/// The API reports how much of the buffer it filled in, which can never be
/// more than the buffer holds; a length beyond the buffer is clamped instead
/// of reading out of bounds.
pub(crate) fn image_name_from_buffer(buffer: &[u16], length: usize) -> String {
    let length = length.min(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn shortcut(path: &str, title: &str, keywords: &[&str]) -> ScannedShortcut {
        ScannedShortcut {
            path: PathBuf::from(path),
            title: title.to_string(),
            keywords: keywords.iter().map(|keyword| keyword.to_string()).collect(),
            target: Some("C:\\Program Files\\App\\app.exe".to_string()),
        }
    }

    #[test]
    fn maps_scanned_shortcuts_to_app_entries() {
        let entries = shortcuts_to_app_entries(vec![
            shortcut(
                "C:\\Users\\test\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Editor.lnk",
                "Editor",
                &["editor", "text"],
            ),
            shortcut(
                "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Tools\\Browser.lnk",
                "Browser",
                &["browser", "web"],
            ),
        ]);

        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0].path,
            "C:\\Users\\test\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Editor.lnk"
        );
        assert_eq!(entries[0].title, "Editor");
        assert_eq!(entries[0].keywords, vec!["editor", "text"]);
        assert!(entries[0].bundle_id.is_none());
        assert!(entries[0].version.is_none());

        assert_eq!(
            entries[1].path,
            "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\Tools\\Browser.lnk"
        );
        assert_eq!(entries[1].title, "Browser");
        assert_eq!(entries[1].keywords, vec!["browser", "web"]);
        assert!(entries[1].bundle_id.is_none());
        assert!(entries[1].version.is_none());
    }

    #[test]
    fn keeps_the_order_of_the_scan() {
        let entries = shortcuts_to_app_entries(vec![
            shortcut("C:\\a.lnk", "A", &[]),
            shortcut("C:\\b.lnk", "B", &[]),
            shortcut("C:\\c.lnk", "C", &[]),
        ]);
        let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B", "C"]);
    }

    #[test]
    fn empty_scan_maps_to_no_entries() {
        assert!(shortcuts_to_app_entries(Vec::new()).is_empty());
    }

    #[test]
    fn recognizes_shortcut_file_names() {
        assert!(is_shortcut_path("C:\\Programs\\App.lnk"));
        assert!(is_shortcut_path("C:\\Programs\\App.LNK"));
        assert!(is_shortcut_path("C:/Programs/App.lnk"));
        assert!(is_shortcut_path("App.lnk"));
    }

    #[test]
    fn rejects_paths_that_are_not_shortcuts() {
        assert!(!is_shortcut_path("C:\\Programs\\App.exe"));
        assert!(!is_shortcut_path("C:\\Programs\\App"));
        assert!(!is_shortcut_path("C:\\Programs\\"));
        assert!(!is_shortcut_path(""));
        assert!(!is_shortcut_path("C:\\Programs\\App.lnk.bak"));
    }

    #[test]
    fn splits_file_names_on_both_separators() {
        assert_eq!(
            path_file_name("C:\\Program Files\\App\\App.lnk"),
            Some("App.lnk")
        );
        assert_eq!(
            path_file_name("C:/Program Files/App/App.lnk"),
            Some("App.lnk")
        );
        assert_eq!(path_file_name("App.lnk"), Some("App.lnk"));
        assert_eq!(path_file_name("C:\\Program Files\\App\\"), Some(""));
        assert_eq!(path_file_name(""), Some(""));
    }

    #[test]
    fn icon_size_matches_the_front_end_expectation() {
        assert_eq!(REQUESTED_ICON_SIZE, crate::ICON_SIZE);
        assert_eq!(REQUESTED_ICON_SIZE, 64);
    }

    #[test]
    fn truncates_the_image_name_buffer_at_its_end() {
        let buffer: Vec<u16> = "C:\\Windows\\System32\\explorer.exe"
            .encode_utf16()
            .collect();
        let full = image_name_from_buffer(&buffer, buffer.len());
        assert_eq!(full, "C:\\Windows\\System32\\explorer.exe");

        let cut = image_name_from_buffer(&buffer, 3);
        assert_eq!(cut, "C:\\");

        // A length the API cannot report is clamped to the buffer.
        let clamped = image_name_from_buffer(&buffer, buffer.len() + 100);
        assert_eq!(clamped, full);
        assert_eq!(image_name_from_buffer(&buffer, 0), "");
    }

    #[test]
    fn image_name_buffer_is_large_enough() {
        let buffer_len = IMAGE_NAME_BUFFER;
        assert!(buffer_len >= 64);
    }
}
