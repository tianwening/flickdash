//! Favicon fetching with a memory and a disk cache.
//!
//! A web link shows the icon of its site. Asking the web view for that icon
//! means a request to a third party service for every visible link, which is
//! slow on a crowded network and blocked on some of them. The icon is
//! fetched here instead: the first request downloads it and writes it to the
//! cache, every later request is answered from the cache.
//!
//! The site itself is always tried first. Common icon paths come first, then
//! the icons declared in the page head, then the parent domain. Only a host
//! that cannot supply an icon falls back to the third party service.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use tauri::State;

use crate::state::AppState;

/// The largest icon that is stored. Bigger files are rejected.
const MAX_ICON_BYTES: usize = 256 * 1024;

/// The largest part of a page head that is inspected for icon declarations.
const MAX_HTML_BYTES: usize = 256 * 1024;

/// The time budget of a single request.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

/// A host without an icon is retried after this delay.
const NEGATIVE_TTL: Duration = Duration::from_secs(5 * 60);

/// The number of declared icon links that are tried for one page.
const MAX_DECLARED_ICONS: usize = 6;

/// The square canvas every raster icon is normalized to.
const NORMALIZED_ICON_SIZE: u32 = 48;

struct CachedIcon {
    icon: Option<String>,
    expires_at: Option<Instant>,
}

impl CachedIcon {
    fn is_fresh(&self, now: Instant) -> bool {
        self.expires_at.map_or(true, |at| at > now)
    }
}

/// The icons that are already known, by host. A `None` marks a host whose
/// icon could not be found, so it is not asked for again until it expires.
static MEMORY_CACHE: Mutex<Option<HashMap<String, CachedIcon>>> = Mutex::new(None);

fn http_agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| ureq::AgentBuilder::new().timeout(REQUEST_TIMEOUT).build())
}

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

fn is_valid_host(host: &str) -> bool {
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        })
}

fn google_icon_url(host: &str) -> String {
    format!("https://www.google.com/s2/favicons?sz=64&domain={host}")
}

fn is_unreachable(transport: &ureq::Transport) -> bool {
    matches!(
        transport.kind(),
        ureq::ErrorKind::Dns
            | ureq::ErrorKind::ConnectionFailed
            | ureq::ErrorKind::Io
            | ureq::ErrorKind::ProxyConnect
    )
}

enum FetchOutcome {
    Response {
        bytes: Vec<u8>,
        content_type: Option<String>,
        final_url: String,
    },
    HttpError,
    Unreachable,
}

/// Downloads at most `limit` bytes of one address.
fn fetch(url: &str, limit: usize) -> FetchOutcome {
    let response = match http_agent().get(url).call() {
        Ok(response) => response,
        Err(ureq::Error::Transport(transport)) => {
            return if is_unreachable(&transport) {
                FetchOutcome::Unreachable
            } else {
                FetchOutcome::HttpError
            };
        }
        Err(ureq::Error::Status(_, _)) => return FetchOutcome::HttpError,
    };
    let content_type = response.header("content-type").map(str::to_string);
    let final_url = response.get_url().to_string();
    let mut bytes = Vec::new();
    if response
        .into_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.is_empty()
    {
        return FetchOutcome::HttpError;
    }
    FetchOutcome::Response {
        bytes,
        content_type,
        final_url,
    }
}

fn magic_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        return Some("image/x-icon");
    }
    if bytes.starts_with(b"GIF8") {
        return Some("image/gif");
    }
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("image/jpeg");
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() > 12
        && &bytes[4..8] == b"ftyp"
        && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis")
    {
        return Some("image/avif");
    }
    None
}

fn head_lowercase(bytes: &[u8]) -> String {
    let head = &bytes[..bytes.len().min(4096)];
    String::from_utf8_lossy(head).to_ascii_lowercase()
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    head_lowercase(bytes).contains("<svg")
}

fn looks_like_markup(bytes: &[u8]) -> bool {
    let start = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    matches!(
        start
            .iter()
            .copied()
            .find(|byte| !byte.is_ascii_whitespace()),
        Some(b'<')
    )
}

fn normalize_content_type(value: Option<&str>) -> Option<&'static str> {
    let essence = value?.split(';').next()?.trim().to_ascii_lowercase();
    match essence.as_str() {
        "image/png" => Some("image/png"),
        "image/x-icon" | "image/vnd.microsoft.icon" | "image/ico" | "image/icon" => {
            Some("image/x-icon")
        }
        "image/gif" => Some("image/gif"),
        "image/svg+xml" => Some("image/svg+xml"),
        "image/webp" => Some("image/webp"),
        "image/jpeg" | "image/jpg" => Some("image/jpeg"),
        "image/bmp" | "image/x-ms-bmp" => Some("image/bmp"),
        "image/avif" => Some("image/avif"),
        _ => None,
    }
}

/// The mime type an icon is served as.
fn mime_for(bytes: &[u8], content_type: Option<&str>) -> Option<&'static str> {
    if let Some(mime) = magic_mime(bytes) {
        return Some(mime);
    }
    if looks_like_svg(bytes) {
        return Some("image/svg+xml");
    }
    if looks_like_markup(bytes) {
        return None;
    }
    let mime = normalize_content_type(content_type)?;
    if mime == "image/svg+xml" {
        return None;
    }
    Some(mime)
}

enum IconFetch {
    Found(String),
    NotFound,
    Unreachable,
}

fn alpha_bounds(rgba: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (width, height) = rgba.dimensions();
    let mut left = width;
    let mut top = height;
    let mut right = 0;
    let mut bottom = 0;
    let mut found = false;
    for (x, y, pixel) in rgba.enumerate_pixels() {
        if pixel.0[3] > 16 {
            found = true;
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
    }
    found.then_some((left, top, right, bottom))
}

/// Makes a raster icon fill the same square canvas: transparent margins are
/// trimmed and the remaining shape keeps its aspect ratio. Icons that already
/// fill a square are left untouched, and formats that are not decoded here
/// (for example SVG) pass through unchanged.
fn prepare_icon<'a>(bytes: &'a [u8], mime: &'static str) -> Option<(Cow<'a, [u8]>, &'static str)> {
    if !matches!(
        mime,
        "image/png" | "image/x-icon" | "image/jpeg" | "image/bmp"
    ) {
        return Some((Cow::Borrowed(bytes), mime));
    }
    let Ok(decoded) = image::load_from_memory(bytes) else {
        return Some((Cow::Borrowed(bytes), mime));
    };
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return Some((Cow::Borrowed(bytes), mime));
    }
    let (left, top, right, bottom) = alpha_bounds(&rgba)?;
    let content_width = right - left;
    let content_height = bottom - top;
    let content_max = content_width.max(content_height);
    if width == height && content_max == width {
        return Some((Cow::Borrowed(bytes), mime));
    }
    let cropped =
        image::imageops::crop_imm(&rgba, left, top, content_width, content_height).to_image();
    let scale = NORMALIZED_ICON_SIZE as f32 / content_max as f32;
    let target_width =
        ((content_width as f32 * scale).round() as u32).clamp(1, NORMALIZED_ICON_SIZE);
    let target_height =
        ((content_height as f32 * scale).round() as u32).clamp(1, NORMALIZED_ICON_SIZE);
    let resized =
        image::imageops::resize(&cropped, target_width, target_height, FilterType::Lanczos3);
    let mut canvas = RgbaImage::from_pixel(
        NORMALIZED_ICON_SIZE,
        NORMALIZED_ICON_SIZE,
        image::Rgba([0, 0, 0, 0]),
    );
    let offset_x = ((NORMALIZED_ICON_SIZE - target_width) / 2) as i64;
    let offset_y = ((NORMALIZED_ICON_SIZE - target_height) / 2) as i64;
    image::imageops::overlay(&mut canvas, &resized, offset_x, offset_y);
    let mut output = Cursor::new(Vec::new());
    if DynamicImage::ImageRgba8(canvas)
        .write_to(&mut output, ImageFormat::Png)
        .is_err()
    {
        return Some((Cow::Borrowed(bytes), mime));
    }
    Some((Cow::Owned(output.into_inner()), "image/png"))
}

/// Downloads one icon address and returns it as a data URL.
fn fetch_icon(url: &str) -> IconFetch {
    match fetch(url, MAX_ICON_BYTES) {
        FetchOutcome::Response {
            bytes,
            content_type,
            ..
        } => {
            if bytes.len() > MAX_ICON_BYTES {
                return IconFetch::NotFound;
            }
            let Some(mime) = mime_for(&bytes, content_type.as_deref()) else {
                return IconFetch::NotFound;
            };
            let Some((prepared, mime)) = prepare_icon(&bytes, mime) else {
                return IconFetch::NotFound;
            };
            let encoded = base64::engine::general_purpose::STANDARD.encode(prepared.as_ref());
            IconFetch::Found(format!("data:{mime};base64,{encoded}"))
        }
        FetchOutcome::HttpError => IconFetch::NotFound,
        FetchOutcome::Unreachable => IconFetch::Unreachable,
    }
}

enum HtmlFetch {
    Ok { html: String, final_url: String },
    NotFound,
    Unreachable,
}

fn fetch_html(url: &str) -> HtmlFetch {
    match fetch(url, MAX_HTML_BYTES) {
        FetchOutcome::Response {
            mut bytes,
            content_type,
            final_url,
        } => {
            if bytes.len() > MAX_HTML_BYTES {
                bytes.truncate(MAX_HTML_BYTES);
            }
            let is_html = content_type.as_deref().is_some_and(|value| {
                let value = value.to_ascii_lowercase();
                value.contains("html") || value.starts_with("text/")
            });
            if !is_html && !looks_like_markup(&bytes) {
                return HtmlFetch::NotFound;
            }
            HtmlFetch::Ok {
                html: String::from_utf8_lossy(&bytes).into_owned(),
                final_url,
            }
        }
        FetchOutcome::HttpError => HtmlFetch::NotFound,
        FetchOutcome::Unreachable => HtmlFetch::Unreachable,
    }
}

fn decode_numeric_entity(entity: &str) -> Option<char> {
    let digits = entity.strip_prefix('#')?;
    let value = if let Some(hex) = digits
        .strip_prefix('x')
        .or_else(|| digits.strip_prefix('X'))
    {
        u32::from_str_radix(hex, 16).ok()?
    } else {
        digits.parse::<u32>().ok()?
    };
    char::from_u32(value)
}

fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let tail = &rest[index..];
        if let Some(semi) = tail.find(';') {
            let decoded = match &tail[1..semi] {
                "amp" => Some('&'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "lt" => Some('<'),
                "gt" => Some('>'),
                entity => decode_numeric_entity(entity),
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &tail[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

fn parse_attributes(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut attributes = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        if name_start == i {
            i += 1;
            continue;
        }
        let name = tag[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let value = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let raw = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let value = &tag[value_start..i];
                if i < bytes.len() {
                    i += 1;
                }
                value
            } else {
                let value_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                &tag[value_start..i]
            };
            decode_entities(raw)
        } else {
            String::new()
        };
        attributes.push((name, value));
    }
    attributes
}

fn resolve_url(base_url: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("data:")
        || lower.starts_with("javascript:")
        || lower.starts_with("mailto:")
        || lower.starts_with("blob:")
    {
        return None;
    }
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return Some(href.to_string());
    }
    let (scheme, rest) = base_url.split_once("://")?;
    if let Some(protocol_relative) = href.strip_prefix("//") {
        return Some(format!("{scheme}://{protocol_relative}"));
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return None;
    }
    let origin = format!("{scheme}://{authority}");
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    if href.starts_with('#') {
        return None;
    }
    let path = &rest[authority_end..];
    let path_only = path.split(['?', '#']).next().unwrap_or("");
    if href.starts_with('?') {
        let path_only = if path_only.is_empty() { "/" } else { path_only };
        return Some(format!("{origin}{path_only}{href}"));
    }
    let dir = match path_only.rfind('/') {
        Some(index) => &path_only[..=index],
        None => "/",
    };
    Some(format!("{origin}{dir}{href}"))
}

fn icon_attribute(attributes: &[(String, String)]) -> Option<(u8, String)> {
    let rel = attributes
        .iter()
        .find(|(name, _)| name == "rel")?
        .1
        .to_ascii_lowercase();
    let tokens: Vec<&str> = rel.split_whitespace().collect();
    let priority = if tokens.contains(&"icon") {
        0
    } else if tokens.contains(&"apple-touch-icon")
        || tokens.contains(&"apple-touch-icon-precomposed")
    {
        1
    } else {
        return None;
    };
    let href = attributes.iter().find(|(name, _)| name == "href")?.1.trim();
    if href.is_empty() {
        return None;
    }
    Some((priority, href.to_string()))
}

/// The icon addresses declared by `<link>` tags in a page, in a sensible
/// order: ordinary icons first, then touch icons, then document order.
fn declared_icons(html: &str, base_url: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut found: Vec<(u8, String)> = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = lower[cursor..].find("<link") {
        let start = cursor + offset;
        let after = start + 5;
        let boundary = lower[after..].chars().next();
        let is_boundary = matches!(boundary, None | Some('>') | Some('/'))
            || boundary.is_some_and(|ch| ch.is_ascii_whitespace());
        if !is_boundary {
            cursor = after;
            continue;
        }
        let Some(close) = lower[after..].find('>') else {
            break;
        };
        let end = after + close;
        let attributes = parse_attributes(&html[after..end]);
        if let Some((priority, href)) = icon_attribute(&attributes) {
            if let Some(url) = resolve_url(base_url, &href) {
                found.push((priority, url));
            }
        }
        cursor = end + 1;
    }
    found.sort_by_key(|(priority, _)| *priority);
    let mut urls = Vec::new();
    for (_, url) in found {
        if !urls.contains(&url) {
            urls.push(url);
            if urls.len() >= MAX_DECLARED_ICONS {
                break;
            }
        }
    }
    urls
}

enum HostIcon {
    Found(String),
    NotFound,
    Unreachable,
}

fn fetch_host_icon(host: &str) -> HostIcon {
    for path in ["/favicon.ico", "/apple-touch-icon.png"] {
        match fetch_icon(&format!("https://{host}{path}")) {
            IconFetch::Found(icon) => return HostIcon::Found(icon),
            IconFetch::Unreachable => return HostIcon::Unreachable,
            IconFetch::NotFound => {}
        }
    }
    match fetch_html(&format!("https://{host}/")) {
        HtmlFetch::Ok { html, final_url } => {
            for url in declared_icons(&html, &final_url) {
                if let IconFetch::Found(icon) = fetch_icon(&url) {
                    return HostIcon::Found(icon);
                }
            }
            HostIcon::NotFound
        }
        HtmlFetch::NotFound => HostIcon::NotFound,
        HtmlFetch::Unreachable => HostIcon::Unreachable,
    }
}

/// Reads the cached icon of a host.
fn read_cache(data_dir: &Path, host: &str) -> Option<String> {
    let path = cache_file(data_dir, host);
    let bytes = std::fs::read(&path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mime = mime_for(&bytes, None)?;
    let (prepared, mime) = prepare_icon(&bytes, mime)?;
    if let Cow::Owned(normalized) = &prepared {
        let _ = std::fs::write(&path, normalized);
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(prepared.as_ref());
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
            if entry.is_fresh(Instant::now()) {
                return entry.icon.clone();
            }
        }
    }
    let icon = read_cache(data_dir, host).or_else(|| {
        let mut found = match fetch_host_icon(host) {
            HostIcon::Found(icon) => Some(icon),
            HostIcon::NotFound | HostIcon::Unreachable => None,
        };
        if found.is_none() {
            if let Some(parent) = parent_domain(host) {
                if let HostIcon::Found(parent_icon) = fetch_host_icon(parent) {
                    found = Some(parent_icon);
                }
            }
        }
        if found.is_none() {
            if let IconFetch::Found(google_icon) = fetch_icon(&google_icon_url(host)) {
                found = Some(google_icon);
            }
        }
        if let Some(icon) = &found {
            write_cache(data_dir, host, icon);
        }
        found
    });
    if let Ok(mut guard) = MEMORY_CACHE.lock() {
        let cache = guard.get_or_insert_with(HashMap::new);
        if cache.len() >= crate::icons::ICON_CACHE_LIMIT {
            if let Some(key) = cache.keys().next().cloned() {
                cache.remove(&key);
            }
        }
        cache.insert(
            host.to_string(),
            CachedIcon {
                expires_at: if icon.is_some() {
                    None
                } else {
                    Some(Instant::now() + NEGATIVE_TTL)
                },
                icon: icon.clone(),
            },
        );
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
    if !is_valid_host(&host) {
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
        assert_eq!(
            mime_for(
                &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00],
                None
            ),
            Some("image/png")
        );
        assert_eq!(
            mime_for(&[0x00, 0x00, 0x01, 0x00, 0x01], None),
            Some("image/x-icon")
        );
        assert_eq!(
            mime_for(b"<svg xmlns=\"http://www.w3.org/2000/svg\"", None),
            Some("image/svg+xml")
        );
        assert_eq!(
            mime_for(
                b"  <?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"",
                None
            ),
            Some("image/svg+xml")
        );
        assert_eq!(
            mime_for(b"\xff\xd8\xff\xe0jpeg", Some("image/jpeg")),
            Some("image/jpeg")
        );
        assert_eq!(
            mime_for(
                b"opaque bytes",
                Some("image/vnd.microsoft.icon; charset=binary")
            ),
            Some("image/x-icon")
        );
        assert_eq!(
            mime_for(b"<html><body>not found</body></html>", Some("image/png")),
            None
        );
        assert_eq!(
            mime_for(b"<html>no icon</html>", Some("image/svg+xml")),
            None
        );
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

    fn test_png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
        let mut image = image::RgbaImage::new(width, height);
        for (x, y, slot) in image.enumerate_pixels_mut() {
            *slot = image::Rgba(pixel(x, y));
        }
        let mut output = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image)
            .write_to(&mut output, ImageFormat::Png)
            .expect("test png encodes");
        output.into_inner()
    }

    fn ico_with_png_entry(png: &[u8], width: u8, height: u8) -> Vec<u8> {
        let mut ico = vec![0, 0, 1, 0, 1, 0, width, height, 0, 0, 1, 0, 32, 0];
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(22u32.to_le_bytes());
        ico.extend_from_slice(png);
        ico
    }

    #[test]
    fn raster_icons_are_trimmed_and_scaled_into_one_square_canvas() {
        let full = test_png(32, 32, |_, _| [10, 20, 30, 255]);
        let (prepared, mime) = prepare_icon(&full, "image/png").expect("square icon passes");
        assert!(matches!(&prepared, Cow::Borrowed(_)));
        assert_eq!(mime, "image/png");

        let centered = test_png(64, 64, |x, y| {
            if (20..44).contains(&x) && (20..44).contains(&y) {
                [220, 40, 60, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let (prepared, mime) = prepare_icon(&centered, "image/png").expect("margins are trimmed");
        assert!(matches!(&prepared, Cow::Owned(_)));
        assert_eq!(mime, "image/png");
        let decoded = image::load_from_memory(&prepared)
            .expect("normalized icon decodes")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (48, 48));
        assert_eq!(alpha_bounds(&decoded), Some((0, 0, 48, 48)));
        let (again, _) = prepare_icon(&prepared, mime).expect("normalized icon is kept");
        assert!(matches!(&again, Cow::Borrowed(_)));

        let portrait = test_png(64, 64, |x, y| {
            if (10..30).contains(&x) && (4..60).contains(&y) {
                [30, 120, 220, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let (prepared, mime) = prepare_icon(&portrait, "image/png").expect("portrait icon fits");
        assert_eq!(mime, "image/png");
        let decoded = image::load_from_memory(&prepared)
            .expect("normalized portrait decodes")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (48, 48));
        let (left, top, right, bottom) = alpha_bounds(&decoded).expect("visible content remains");
        assert_eq!(top, 0);
        assert_eq!(bottom, 48);
        assert!(right - left < 30);
        assert_eq!((right - left).max(bottom - top), 48);
        let (again, _) = prepare_icon(&prepared, mime).expect("normalized portrait is kept");
        assert!(matches!(&again, Cow::Borrowed(_)));

        let wrapped = ico_with_png_entry(&centered, 64, 64);
        let (prepared, mime) = prepare_icon(&wrapped, "image/x-icon").expect("ico is normalized");
        assert!(matches!(&prepared, Cow::Owned(_)));
        assert_eq!(mime, "image/png");
        let decoded = image::load_from_memory(&prepared)
            .expect("normalized ico decodes")
            .to_rgba8();
        assert_eq!(alpha_bounds(&decoded), Some((0, 0, 48, 48)));
    }

    #[test]
    fn blank_icons_are_rejected_and_other_formats_pass_through() {
        let blank = test_png(16, 16, |_, _| [0, 0, 0, 0]);
        assert!(prepare_icon(&blank, "image/png").is_none());

        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        let (prepared, mime) = prepare_icon(svg, "image/svg+xml").expect("svg passes through");
        assert!(matches!(&prepared, Cow::Borrowed(_)));
        assert_eq!(mime, "image/svg+xml");

        let malformed = b"\x89PNG\r\n\x1a\n";
        let (prepared, mime) =
            prepare_icon(malformed, "image/png").expect("malformed raster passes through");
        assert!(matches!(&prepared, Cow::Borrowed(_)));
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn declared_icons_are_ordered_and_resolved_against_the_page() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="/app.css">
            <link rel="apple-touch-icon" href="/touch.png">
            <link rel="shortcut icon" href='/favicon-32x32.png?v=2&amp;x=1'>
            <link rel="ICON" href="assets/site.svg">
            <link rel="icon" href="&#x2F;numeric.png">
            <link rel="icon" href="//cdn.example.net/icon.png">
            <link rel="mask-icon" href="/mask.svg">
        </head></html>"#;
        let urls = declared_icons(html, "https://www.example.com/blog/");
        assert_eq!(
            urls,
            vec![
                "https://www.example.com/favicon-32x32.png?v=2&x=1",
                "https://www.example.com/blog/assets/site.svg",
                "https://www.example.com/numeric.png",
                "https://cdn.example.net/icon.png",
                "https://www.example.com/touch.png",
            ]
        );
    }

    #[test]
    fn declared_icons_ignore_page_assets_and_unsafe_urls() {
        let html = r#"<html><head>
            <link rel="preload" href="/font.woff2">
            <link rel="icon" href="data:image/png;base64,AAAA">
            <link rel="apple-touch-icon" href="javascript:alert(1)">
            <link rel="icon" href="   ">
        </head></html>"#;
        assert!(declared_icons(html, "https://example.com/").is_empty());
    }

    #[test]
    fn hosts_are_validated_before_building_urls_or_cache_paths() {
        assert!(is_valid_host("example.com"));
        assert!(is_valid_host("sub-1.example.co.uk"));
        assert!(!is_valid_host(""));
        assert!(!is_valid_host("localhost"));
        assert!(!is_valid_host("../example.com"));
        assert!(!is_valid_host("example.com/icon"));
        assert!(!is_valid_host("exa mple.com"));
        assert!(!is_valid_host("example..com"));
        assert!(!is_valid_host("example.com?x=1"));
    }

    #[test]
    fn subdomains_fall_back_to_the_parent_domain() {
        assert_eq!(parent_domain("search.bilibili.com"), Some("bilibili.com"));
        assert_eq!(parent_domain("example.com"), None);
        assert_eq!(parent_domain("www.example.com"), Some("example.com"));
    }

    #[test]
    fn failures_expire_while_found_icons_stay_cached() {
        let now = Instant::now();
        let failure = CachedIcon {
            icon: None,
            expires_at: Some(now + NEGATIVE_TTL),
        };
        assert!(failure.is_fresh(now));
        let expired = CachedIcon {
            icon: None,
            expires_at: Some(now),
        };
        assert!(!expired.is_fresh(now));
        let found = CachedIcon {
            icon: Some("data:image/png;base64,AAAA".to_string()),
            expires_at: None,
        };
        assert!(found.is_fresh(now));
    }
}
