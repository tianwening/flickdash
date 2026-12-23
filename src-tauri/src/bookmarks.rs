use flickdash_core::bookmarks::{
    is_allowed_bookmark_url, parse_chromium_bookmarks, read_firefox_bookmarks,
    search_bookmarks as core_search, Bookmark, BookmarkMatch,
};
use flickdash_platform::bookmarks::{default_bookmark_sources, BookmarkFileKind, BookmarkSource};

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
pub fn bookmarks_search(query: String, limit: Option<usize>) -> Result<Vec<BookmarkMatch>, String> {
    let sources = default_bookmark_sources();
    let items = load_from_sources_checked(&sources)?;
    Ok(search(&items, &query, limit.unwrap_or(50).min(200)))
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
