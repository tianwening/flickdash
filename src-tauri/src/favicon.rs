//! Favicon fetching with a memory and a disk cache.
//!
//! A web link shows the icon of its site. Asking the web view for that icon
//! means a request to a third party service for every visible link, which is
//! slow on a crowded network and blocked on some of them. The icon is
//! fetched here instead: the first request downloads it and writes it to the
//! cache, every later request is answered from the cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;

use base64::Engine;
use tauri::State;

use crate::state::AppState;

/// The largest icon that is stored. Bigger files are rejected.
const MAX_ICON_BYTES: usize = 256 * 1024;

/// The time budget of a single request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

/// The icons that are already known, by host. A `None` marks a host whose
/// icon could not be found, so it is not asked for again.
static MEMORY_CACHE: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

/// The file that holds the cached icon of a host.
fn cache_file(data_dir: &Path, host: &str) -> PathBuf {
    data_dir.join("favicons").join(format!("{host}.icon"))
}

/// Returns the parent domain when `host` has more than two labels (for example
/// `search.bilibili.com` -> `bilibili.com`).
fn parent_domain(host: &str) -> Option<&str> {
    let (first, rest) = host.split_once('.')?;
    if first.is_empty() || !rest.contains('.') {
        return None;
    }
    Some(rest)
}

/// The addresses that are tried for a host, in order. The site itself comes
/// first: it is the fastest and the only one that works on a network where
/// third party services are blocked.
fn candidates(host: &str) -> Vec<String> {
    let mut urls = vec![
        format!("https://{host}/favicon.ico"),
        format!("https://{host}/apple-touch-icon.png"),
    ];
    if let Some(parent) = parent_domain(host) {
        urls.push(format!("https://{parent}/favicon.ico"));
        urls.push(format!("https://{parent}/apple-touch-icon.png"));
    }
    urls.push(format!("https://www.google.com/s2/favicons?sz=64&domain={host}"));
    urls
}

/// The mime type an icon is served as.
fn mime_for(bytes: &[u8], content_type: Option<&str>) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        return Some("image/svg+xml");
    }
    if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    match content_type {
        Some(value) if value.starts_with("image/") => Some("image/png"),
        _ => None,
    }
}

/// Downloads one candidate and returns the icon as a data URL.
fn download(url: &str) -> Option<String> {
    let agent = ureq::AgentBuilder::new().timeout(REQUEST_TIMEOUT).build();
    let response = agent.get(url).call().ok()?;
    let content_type = response.header("content-type").map(str::to_string);
    let mut bytes = Vec::new();
    // One byte more than allowed, so a too large icon is detected instead of
    // silently truncated.
    response
        .into_reader()
        .take(MAX_ICON_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.is_empty() || bytes.len() > MAX_ICON_BYTES {
        return None;
    }
    let mime = mime_for(&bytes, content_type.as_deref())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

/// Reads the cached icon of a host.
fn read_cache(data_dir: &Path, host: &str) -> Option<String> {
    let bytes = std::fs::read(cache_file(data_dir, host)).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mime = mime_for(&bytes, None)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

/// Writes the icon of a host to the cache.
fn write_cache(data_dir: &Path, host: &str, data_url: &str) {
    let Some(encoded) = data_url.split_once(',').map(|(_, rest)| rest) else {
        return;
    };
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        return;
    };
    let path = cache_file(data_dir, host);
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let _ = std::fs::write(path, bytes);
}

/// The icon of a host, or `None` when the host has no icon.
fn resolve(data_dir: &Path, host: &str) -> Option<String> {
    if let Ok(mut guard) = MEMORY_CACHE.lock() {
        let cache = guard.get_or_insert_with(HashMap::new);
        if let Some(entry) = cache.get(host) {
            return entry.clone();
        }
    }
    let icon = read_cache(data_dir, host).or_else(|| {
        for url in candidates(host) {
            if let Some(icon) = download(&url) {
                write_cache(data_dir, host, &icon);
                return Some(icon);
            }
        }
        None
    });
    if let Ok(mut guard) = MEMORY_CACHE.lock() {
        guard
            .get_or_insert_with(HashMap::new)
            .insert(host.to_string(), icon.clone());
    }
    icon
}

/// The icon of a host as a data URL, or `None` when the host has no icon.
#[tauri::command]
pub async fn favicon_fetch(
    state: State<'_, AppState>,
    host: String,
) -> Result<Option<String>, String> {
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') || host.contains(char::is_whitespace) {
        return Ok(None);
    }
    let data_dir = state.data_dir.clone();
    // The download blocks, so it runs on a worker thread and never keeps the
    // command runtime busy.
    let icon = tauri::async_runtime::spawn_blocking(move || resolve(&data_dir, &host))
        .await
        .map_err(|error| error.to_string())?;
    Ok(icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_the_mime_type_of_an_icon() {
        assert_eq!(mime_for(&[0x89, b'P', b'N', b'G', 0x0d], None), Some("image/png"));
        assert_eq!(
            mime_for(&[0x00, 0x00, 0x01, 0x00, 0x01], None),
            Some("image/x-icon")
        );
        assert_eq!(mime_for(b"<svg xmlns=\"http://www.w3.org/2000/svg\"", None), Some("image/svg+xml"));
        assert_eq!(mime_for(b"not an icon", None), None);
        assert_eq!(mime_for(b"not an icon", Some("text/html")), None);
    }

    #[test]
    fn writes_and_reads_the_cached_icon() {
        let dir = std::env::temp_dir().join(format!("flickdash-favicon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let host = "example.com";
        let icon = "data:image/png;base64,iVBORw0KGgo=";
        write_cache(&dir, host, icon);
        let read = read_cache(&dir, host).expect("the cached icon is read back");
        assert!(read.starts_with("data:image/png;base64,"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_candidates_start_at_the_site_itself() {
        let urls = candidates("example.com");
        assert_eq!(urls[0], "https://example.com/favicon.ico");
        assert!(urls.iter().all(|url| url.contains("example.com")));
    }

    #[test]
    fn subdomain_candidates_try_parent_domain_before_google() {
        let urls = candidates("search.bilibili.com");
        assert_eq!(urls[0], "https://search.bilibili.com/favicon.ico");
        assert_eq!(urls[2], "https://bilibili.com/favicon.ico");
        assert_eq!(urls[3], "https://bilibili.com/apple-touch-icon.png");
        assert!(urls[4].contains("google.com/s2/favicons"));
    }
}
