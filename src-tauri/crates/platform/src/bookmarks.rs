use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Arc,
    Vivaldi,
    Firefox,
}

impl BrowserKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Edge => "edge",
            Self::Brave => "brave",
            Self::Arc => "arc",
            Self::Vivaldi => "vivaldi",
            Self::Firefox => "firefox",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkFileKind {
    ChromiumJson,
    FirefoxSqlite,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkSource {
    pub browser: BrowserKind,
    pub profile: String,
    pub path: PathBuf,
    pub kind: BookmarkFileKind,
}

/// Discovers Chromium `Bookmarks` JSON files directly inside `user_data_dir`
/// profiles (e.g. `Default`, `Profile 1`, `Profile 2`).
pub fn discover_chromium_bookmarks(
    browser: BrowserKind,
    user_data_dir: &Path,
) -> Vec<BookmarkSource> {
    let mut sources = Vec::new();
    let Ok(entries) = std::fs::read_dir(user_data_dir) else {
        return sources;
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "Default" || name.starts_with("Profile ") {
                Some((name, path))
            } else {
                None
            }
        })
        .collect();
    dirs.sort_by(|left, right| left.0.cmp(&right.0));
    for (profile, dir) in dirs {
        let bookmarks_file = dir.join("Bookmarks");
        if bookmarks_file.is_file() {
            sources.push(BookmarkSource {
                browser,
                profile,
                path: bookmarks_file,
                kind: BookmarkFileKind::ChromiumJson,
            });
        }
    }
    sources
}

/// Discovers Firefox `places.sqlite` files inside profile directories under
/// `profiles_dir`.
pub fn discover_firefox_bookmarks(profiles_dir: &Path) -> Vec<BookmarkSource> {
    let mut sources = Vec::new();
    let Ok(entries) = std::fs::read_dir(profiles_dir) else {
        return sources;
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            Some((name, path))
        })
        .collect();
    dirs.sort_by(|left, right| left.0.cmp(&right.0));
    for (profile, dir) in dirs {
        let places = dir.join("places.sqlite");
        if places.is_file() {
            sources.push(BookmarkSource {
                browser: BrowserKind::Firefox,
                profile,
                path: places,
                kind: BookmarkFileKind::FirefoxSqlite,
            });
        }
    }
    sources
}

/// Discovers bookmark sources under a macOS `~/Library/Application Support` root.
pub fn discover_macos_sources(app_support: &Path) -> Vec<BookmarkSource> {
    let mut sources = Vec::new();
    let chromium = [
        (BrowserKind::Chrome, "Google/Chrome"),
        (BrowserKind::Edge, "Microsoft Edge"),
        (BrowserKind::Brave, "BraveSoftware/Brave-Browser"),
        (BrowserKind::Arc, "Arc/User Data"),
        (BrowserKind::Vivaldi, "Vivaldi"),
    ];
    for (browser, rel) in chromium {
        sources.extend(discover_chromium_bookmarks(browser, &app_support.join(rel)));
    }
    sources.extend(discover_firefox_bookmarks(
        &app_support.join("Firefox/Profiles"),
    ));
    sources
}

/// Discovers bookmark sources under Windows `%LOCALAPPDATA%` and `%APPDATA%` roots.
pub fn discover_windows_sources(local_app_data: &Path, app_data: &Path) -> Vec<BookmarkSource> {
    let mut sources = Vec::new();
    let chromium = [
        (BrowserKind::Chrome, "Google/Chrome/User Data"),
        (BrowserKind::Edge, "Microsoft/Edge/User Data"),
        (BrowserKind::Brave, "BraveSoftware/Brave-Browser/User Data"),
        (BrowserKind::Arc, "Arc/User Data"),
        (BrowserKind::Vivaldi, "Vivaldi/User Data"),
    ];
    for (browser, rel) in chromium {
        sources.extend(discover_chromium_bookmarks(
            browser,
            &local_app_data.join(rel),
        ));
    }
    sources.extend(discover_firefox_bookmarks(
        &app_data.join("Mozilla/Firefox/Profiles"),
    ));
    sources
}

/// Returns bookmark sources for the current user on the active OS.
pub fn default_bookmark_sources() -> Vec<BookmarkSource> {
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let app_support = PathBuf::from(home).join("Library/Application Support");
            return discover_macos_sources(&app_support);
        }
        Vec::new()
    }
    #[cfg(target_os = "windows")]
    {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
        match (local, roaming) {
            (Some(local), Some(roaming)) => discover_windows_sources(&local, &roaming),
            (Some(local), None) => discover_windows_sources(&local, &local),
            (None, Some(roaming)) => {
                discover_firefox_bookmarks(&roaming.join("Mozilla/Firefox/Profiles"))
            }
            (None, None) => Vec::new(),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn discovers_macos_chromium_and_firefox_sources() {
        let dir = tempfile::tempdir().unwrap();
        let chrome_default = dir.path().join("Google/Chrome/Default");
        fs::create_dir_all(&chrome_default).unwrap();
        fs::write(chrome_default.join("Bookmarks"), "{}").unwrap();

        let chrome_p1 = dir.path().join("Google/Chrome/Profile 1");
        fs::create_dir_all(&chrome_p1).unwrap();
        fs::write(chrome_p1.join("Bookmarks"), "{}").unwrap();

        let edge_default = dir.path().join("Microsoft Edge/Default");
        fs::create_dir_all(&edge_default).unwrap();
        fs::write(edge_default.join("Bookmarks"), "{}").unwrap();

        let ff = dir.path().join("Firefox/Profiles/abc.default-release");
        fs::create_dir_all(&ff).unwrap();
        fs::write(ff.join("places.sqlite"), b"").unwrap();

        let sources = discover_macos_sources(dir.path());
        assert_eq!(sources.len(), 4);
        assert_eq!(sources[0].browser, BrowserKind::Chrome);
        assert_eq!(sources[0].profile, "Default");
        assert_eq!(sources[1].browser, BrowserKind::Chrome);
        assert_eq!(sources[1].profile, "Profile 1");
        assert_eq!(sources[2].browser, BrowserKind::Edge);
        assert_eq!(sources[3].browser, BrowserKind::Firefox);
        assert_eq!(sources[3].kind, BookmarkFileKind::FirefoxSqlite);
    }

    #[test]
    fn discovers_windows_chromium_and_firefox_sources() {
        let dir = tempfile::tempdir().unwrap();
        let local = dir.path().join("Local");
        let roaming = dir.path().join("Roaming");

        let brave = local.join("BraveSoftware/Brave-Browser/User Data/Default");
        fs::create_dir_all(&brave).unwrap();
        fs::write(brave.join("Bookmarks"), "{}").unwrap();

        let ff = roaming.join("Mozilla/Firefox/Profiles/xyz.default");
        fs::create_dir_all(&ff).unwrap();
        fs::write(ff.join("places.sqlite"), b"").unwrap();

        let sources = discover_windows_sources(&local, &roaming);
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].browser, BrowserKind::Brave);
        assert_eq!(sources[0].kind, BookmarkFileKind::ChromiumJson);
        assert_eq!(sources[1].browser, BrowserKind::Firefox);
        assert_eq!(sources[1].kind, BookmarkFileKind::FirefoxSqlite);
    }
}
