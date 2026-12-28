use flickdash_core::bookmarks::{
    is_allowed_bookmark_url, parse_chromium_bookmarks, read_firefox_bookmarks,
    search_bookmarks as core_search, Bookmark, BookmarkMatch,
};
use flickdash_platform::bookmarks::{default_bookmark_sources, BookmarkFileKind, BookmarkSource};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::{AppHandle, Manager};

/// The preference that holds the browsers the user wants to read bookmarks
/// from. An empty list means every discovered browser is enabled.
pub const BOOKMARK_BROWSERS_SETTING: &str = "bookmarks.browsers";

/// One browser that Flickdash can read bookmarks from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BookmarkBrowserInfo {
    /// The stable browser id, for example `chrome`.
    pub browser: String,
    /// The profiles the bookmarks were found in.
    pub profiles: Vec<String>,
    /// How many bookmarks the browser contributes.
    pub count: usize,
}

/// Loads bookmarks on demand from discovered browser sources without logging
/// or persisting bookmark content.
pub fn load_from_sources_checked(sources: &[BookmarkSource]) -> Result<Vec<Bookmark>, String> {
    let mut out = Vec::new();
    let mut denied_sources: Vec<String> = Vec::new();
    for source in sources {
        let browser = source.browser.as_str();
        match source.kind {
            BookmarkFileKind::ChromiumJson => {
                match std::fs::read_to_string(&source.path) {
                    Ok(raw) => {
                        if let Ok(parsed) = parse_chromium_bookmarks(browser, &source.profile, &raw)
                        {
                            out.extend(parsed);
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
                        denied_sources.push(browser.to_string());
                    }
                    Err(_) => {}
                }
            }
            BookmarkFileKind::FirefoxSqlite => {
                match read_firefox_bookmarks(&source.profile, &source.path) {
                    Ok(parsed) => out.extend(parsed),
                    Err(err)
                        if err.contains("Permission denied")
                            || err.contains("Operation not permitted") =>
                    {
                        denied_sources.push(browser.to_string());
                    }
                    Err(_) => {}
                }
            }
        }
    }
    if out.is_empty() && !denied_sources.is_empty() {
        denied_sources.sort();
        denied_sources.dedup();
        return Err(format!(
            "error.bookmarks.permission_denied: {}",
            denied_sources.join(", ")
        ));
    }
    Ok(out)
}

#[allow(dead_code)]
pub fn load_from_sources(sources: &[BookmarkSource]) -> Vec<Bookmark> {
    load_from_sources_checked(sources).unwrap_or_default()
}

#[allow(dead_code)]
pub fn load_default_bookmarks() -> Vec<Bookmark> {
    let sources = default_bookmark_sources();
    load_from_sources(&sources)
}

pub fn search(items: &[Bookmark], query: &str, limit: usize) -> Vec<BookmarkMatch> {
    core_search(items, query, limit)
}

pub fn validate_open_url(url: &str) -> Result<(), String> {
    if !is_allowed_bookmark_url(url) {
        return Err("bookmark URL must use http:// or https://".to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn bookmarks_search(
    app: AppHandle,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<BookmarkMatch>, String> {
    // Reading the browser bookmark files happens for every query as the user
    // types; keep those disk reads and JSON/SQLite parsing off the window
    // thread so the input stays responsive.
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<BookmarkMatch>, String> {
        let sources = enabled_sources(&app);
        let items = load_from_sources_checked(&sources)?;
        Ok(search(&items, &query, limit.unwrap_or(items.len())))
    })
    .await
    .map_err(|_| "error.bookmarks.load_failed".to_string())?
}

/// The browsers the user enabled, or every discovered browser when nothing
/// was chosen yet.
fn enabled_browsers(app: &AppHandle) -> Option<Vec<String>> {
    let raw = app
        .try_state::<crate::state::AppState>()
        .and_then(|state| {
            state
                .store
                .lock()
                .ok()
                .and_then(|store| store.get_setting(BOOKMARK_BROWSERS_SETTING).ok().flatten())
        })?;
    let parsed: Vec<String> = serde_json::from_str(&raw).ok()?;
    if parsed.is_empty() {
        None
    } else {
        Some(parsed)
    }
}

/// The discovered sources that the user did not switch off.
fn enabled_sources(app: &AppHandle) -> Vec<BookmarkSource> {
    let sources = default_bookmark_sources();
    match enabled_browsers(app) {
        Some(enabled) => sources
            .into_iter()
            .filter(|source| enabled.iter().any(|id| id == source.browser.as_str()))
            .collect(),
        None => sources,
    }
}

/// The browsers that Fickdash can read bookmarks from, with the number of
/// bookmarks each one contributes.
#[tauri::command]
pub async fn bookmark_browsers(_app: AppHandle) -> Result<Vec<BookmarkBrowserInfo>, String> {
    tauri::async_runtime::spawn_blocking(
        || -> Result<Vec<BookmarkBrowserInfo>, String> {
            let sources = default_bookmark_sources();
            let mut grouped: BTreeMap<String, (Vec<String>, usize)> = BTreeMap::new();
            for source in &sources {
                let items =
                    load_from_sources_checked(std::slice::from_ref(source)).unwrap_or_default();
                let entry = grouped
                    .entry(source.browser.as_str().to_string())
                    .or_insert_with(|| (Vec::new(), 0));
                entry.0.push(source.profile.clone());
                entry.1 += items.len();
            }
            Ok(grouped
                .into_iter()
                .map(|(browser, (profiles, count))| BookmarkBrowserInfo {
                    browser,
                    profiles,
                    count,
                })
                .collect())
        },
    )
    .await
    .map_err(|_| "error.bookmarks.load_failed".to_string())?
}

#[tauri::command]
pub fn bookmark_open(url: String) -> Result<(), String> {
    validate_open_url(&url)?;
    flickdash_platform::open_target(&url).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_allowed_bookmark_urls_only() {
        assert!(validate_open_url("https://example.com").is_ok());
        assert!(validate_open_url("http://docs.rs/crate").is_ok());
        assert!(validate_open_url("javascript:alert(1)").is_err());
        assert!(validate_open_url("file:///etc/passwd").is_err());
    }
}
