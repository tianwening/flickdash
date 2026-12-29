//! Streams local media and PDF previews from authorized roots to the webview.
//!
//! Everything is served through a private URI scheme, so the page never gets
//! a `file://` URL and the backend keeps enforcing the authorized root list.
//! Responses support single byte ranges, which is what video elements need.

use flickdash_core::files::{self, AuthorizedRoots};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use tauri::http::header::{
    ACCEPT_RANGES, ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
};
use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager};

use crate::tools::Tools;

pub const MEDIA_SCHEME: &str = "flickdash-media";

const MAX_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
const MAX_FULL_BYTES: u64 = 32 * 1024 * 1024;

fn media_mime(path: &std::path::Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    match extension.as_str() {
        "mp4" | "m4v" => Some("video/mp4"),
        "mov" => Some("video/quicktime"),
        "webm" => Some("video/webm"),
        "mkv" => Some("video/x-matroska"),
        "avi" => Some("video/x-msvideo"),
        "wmv" => Some("video/x-ms-wmv"),
        "flv" => Some("video/x-flv"),
        "mp3" => Some("audio/mpeg"),
        "wav" => Some("audio/wav"),
        "flac" => Some("audio/flac"),
        "aac" => Some("audio/aac"),
        "m4a" => Some("audio/mp4"),
        "ogg" => Some("audio/ogg"),
        "opus" => Some("audio/ogg"),
        "aiff" => Some("audio/aiff"),
        "wma" => Some("audio/x-ms-wma"),
        "pdf" => Some("application/pdf"),
        _ => None,
    }
}

pub(crate) fn is_video_path(path: &std::path::Path) -> bool {
    media_mime(path).is_some_and(|mime| mime.starts_with("video/"))
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = (bytes[index + 1] as char).to_digit(16)?;
            let low = (bytes[index + 2] as char).to_digit(16)?;
            output.push((high * 16 + low) as u8);
            index += 3;
        } else {
            output.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(output).ok()
}

fn request_path(request: &Request<Vec<u8>>) -> Option<PathBuf> {
    let raw = request.uri().path();
    let encoded = raw.strip_prefix('/').unwrap_or(raw);
    let decoded = percent_decode(encoded)?;
    if decoded.is_empty() {
        return None;
    }
    let path = PathBuf::from(decoded);
    if !path.is_absolute() || files::has_parent_traversal(&path) {
        return None;
    }
    Some(path)
}

/// Parses one byte range from a `Range` header. `None` means the value is not
/// a `bytes=` range and should be ignored; `Some(Err(()))` is unsatisfiable.
fn parse_range(header: &str, length: u64) -> Option<Result<(u64, u64), ()>> {
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_text, end_text) = first.split_once('-')?;
    if start_text.is_empty() {
        let suffix: u64 = end_text.trim().parse().ok()?;
        if suffix == 0 || length == 0 {
            return Some(Err(()));
        }
        let start = length.saturating_sub(suffix);
        return Some(Ok((start, length - 1)));
    }
    let start: u64 = start_text.trim().parse().ok()?;
    if start >= length {
        return Some(Err(()));
    }
    let end = if end_text.trim().is_empty() {
        length - 1
    } else {
        let requested: u64 = end_text.trim().parse().ok()?;
        requested.min(length - 1)
    };
    if end < start {
        return Some(Err(()));
    }
    Some(Ok((start, end)))
}

fn response_with(
    status: StatusCode,
    headers: &[(&str, String)],
    body: Vec<u8>,
) -> Response<Vec<u8>> {
    let mut builder = Response::builder()
        .status(status)
        .header(ACCESS_CONTROL_ALLOW_ORIGIN, "*");
    for (name, value) in headers {
        builder = builder.header(*name, value);
    }
    builder.body(body).unwrap_or_else(|_| {
        Response::builder()
            .status(StatusCode::INTERNAL_SERVER_ERROR)
            .body(Vec::new())
            .expect("empty response is valid")
    })
}

fn status_response(status: StatusCode) -> Response<Vec<u8>> {
    response_with(status, &[], Vec::new())
}

fn range_not_satisfiable(length: u64) -> Response<Vec<u8>> {
    response_with(
        StatusCode::RANGE_NOT_SATISFIABLE,
        &[(CONTENT_RANGE.as_str(), format!("bytes */{length}"))],
        Vec::new(),
    )
}

fn read_file(path: &std::path::Path, offset: u64, count: u64) -> std::io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset))?;
    }
    let mut buffer = Vec::with_capacity(count as usize);
    file.take(count).read_to_end(&mut buffer)?;
    Ok(buffer)
}

fn respond(request: &Request<Vec<u8>>, roots: Option<&AuthorizedRoots>) -> Response<Vec<u8>> {
    let Some(path) = request_path(request) else {
        return status_response(StatusCode::BAD_REQUEST);
    };
    let Some(mime) = media_mime(&path) else {
        return status_response(StatusCode::FORBIDDEN);
    };
    let Some(roots) = roots else {
        return status_response(StatusCode::FORBIDDEN);
    };
    let Ok(canonical) = roots.validate(&path) else {
        return status_response(StatusCode::FORBIDDEN);
    };
    let Ok(metadata) = std::fs::metadata(&canonical) else {
        return status_response(StatusCode::NOT_FOUND);
    };
    if !metadata.is_file() {
        return status_response(StatusCode::NOT_FOUND);
    }
    let length = metadata.len();
    if request.method() == tauri::http::Method::HEAD {
        return response_with(
            StatusCode::OK,
            &[
                (CONTENT_TYPE.as_str(), mime.to_string()),
                (CONTENT_LENGTH.as_str(), length.to_string()),
                (ACCEPT_RANGES.as_str(), "bytes".to_string()),
            ],
            Vec::new(),
        );
    }
    let range_header = request
        .headers()
        .get(RANGE)
        .and_then(|value| value.to_str().ok());
    if let Some(header) = range_header {
        if let Some(parsed) = parse_range(header, length) {
            let (start, requested_end) = match parsed {
                Ok(range) => range,
                Err(()) => return range_not_satisfiable(length),
            };
            let end = requested_end.min(start + MAX_CHUNK_BYTES - 1);
            let count = end - start + 1;
            let Ok(body) = read_file(&canonical, start, count) else {
                return status_response(StatusCode::INTERNAL_SERVER_ERROR);
            };
            if body.len() as u64 != count {
                return status_response(StatusCode::INTERNAL_SERVER_ERROR);
            }
            return response_with(
                StatusCode::PARTIAL_CONTENT,
                &[
                    (CONTENT_TYPE.as_str(), mime.to_string()),
                    (ACCEPT_RANGES.as_str(), "bytes".to_string()),
                    (
                        CONTENT_RANGE.as_str(),
                        format!("bytes {start}-{end}/{length}"),
                    ),
                    (CONTENT_LENGTH.as_str(), count.to_string()),
                ],
                body,
            );
        }
    }
    if length > MAX_FULL_BYTES {
        return status_response(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let Ok(body) = read_file(&canonical, 0, length) else {
        return status_response(StatusCode::INTERNAL_SERVER_ERROR);
    };
    response_with(
        StatusCode::OK,
        &[
            (CONTENT_TYPE.as_str(), mime.to_string()),
            (CONTENT_LENGTH.as_str(), length.to_string()),
            (ACCEPT_RANGES.as_str(), "bytes".to_string()),
        ],
        body,
    )
}

pub fn handle(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let roots = app.state::<Tools>().authorized_file_roots().ok();
    respond(request, roots.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::Method;

    fn request(uri: &str, range: Option<&str>) -> Request<Vec<u8>> {
        let mut builder = Request::builder().method(Method::GET).uri(uri);
        if let Some(value) = range {
            builder = builder.header(RANGE, value);
        }
        builder.body(Vec::new()).unwrap()
    }

    fn encoded(path: &std::path::Path) -> String {
        let text = path.to_string_lossy();
        let mut encoded = String::new();
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                encoded.push(byte as char);
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
        encoded
    }

    fn fixture() -> (tempfile::TempDir, AuthorizedRoots, PathBuf, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("clip.mp4");
        let data: Vec<u8> = (0..1000u32).map(|value| (value % 251) as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let mut roots = AuthorizedRoots::new();
        roots.add_root(dir.path()).unwrap();
        (dir, roots, path, data)
    }

    #[test]
    fn percent_decoding_and_ranges_cover_the_usual_forms() {
        assert_eq!(
            percent_decode("%2Ftmp%2Fa%20b.mp4").unwrap(),
            "/tmp/a b.mp4"
        );
        assert!(percent_decode("%2").is_none());
        assert_eq!(parse_range("bytes=0-99", 1000), Some(Ok((0, 99))));
        assert_eq!(parse_range("bytes=900-", 1000), Some(Ok((900, 999))));
        assert_eq!(parse_range("bytes=-5", 1000), Some(Ok((995, 999))));
        assert_eq!(parse_range("bytes=990-2000", 1000), Some(Ok((990, 999))));
        assert_eq!(parse_range("bytes=1000-", 1000), Some(Err(())));
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    #[test]
    fn media_mime_only_accepts_streamable_preview_formats() {
        assert_eq!(media_mime(std::path::Path::new("a.mp4")), Some("video/mp4"));
        assert_eq!(
            media_mime(std::path::Path::new("a.MOV")),
            Some("video/quicktime")
        );
        assert_eq!(
            media_mime(std::path::Path::new("a.pdf")),
            Some("application/pdf")
        );
        assert_eq!(media_mime(std::path::Path::new("a.txt")), None);
        assert_eq!(media_mime(std::path::Path::new("noext")), None);
    }

    #[test]
    fn serves_full_files_and_partial_ranges_with_lengths() {
        let (_dir, roots, path, data) = fixture();
        let uri = format!("flickdash-media://localhost/{}", encoded(&path));

        let full = respond(&request(&uri, None), Some(&roots));
        assert_eq!(full.status(), StatusCode::OK);
        assert_eq!(full.headers()[CONTENT_TYPE], "video/mp4");
        assert_eq!(full.headers()[CONTENT_LENGTH], "1000");
        assert_eq!(full.headers()[ACCEPT_RANGES], "bytes");
        assert_eq!(full.body(), &data);

        let partial = respond(&request(&uri, Some("bytes=10-19")), Some(&roots));
        assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(partial.headers()[CONTENT_RANGE], "bytes 10-19/1000");
        assert_eq!(partial.headers()[CONTENT_LENGTH], "10");
        assert_eq!(partial.body(), &data[10..20]);

        let tail = respond(&request(&uri, Some("bytes=-5")), Some(&roots));
        assert_eq!(tail.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(tail.headers()[CONTENT_RANGE], "bytes 995-999/1000");
        assert_eq!(tail.body(), &data[995..]);

        let missing = respond(&request(&uri, Some("bytes=5000-")), Some(&roots));
        assert_eq!(missing.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(missing.headers()[CONTENT_RANGE], "bytes */1000");
    }

    #[test]
    fn caps_large_ranges_and_supports_head() {
        let (_dir, roots, path, _data) = fixture();
        let uri = format!("flickdash-media://localhost/{}", encoded(&path));
        let head = Request::builder()
            .method(Method::HEAD)
            .uri(&uri)
            .body(Vec::new())
            .unwrap();
        let response = respond(&head, Some(&roots));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[CONTENT_LENGTH], "1000");
        assert!(response.body().is_empty());

        let open = respond(&request(&uri, Some("bytes=0-")), Some(&roots));
        assert_eq!(open.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(open.headers()[CONTENT_RANGE], "bytes 0-999/1000");
        assert_eq!(open.body().len(), 1000);
    }

    #[test]
    fn refuses_files_without_roots_outside_roots_or_not_media() {
        let (dir, roots, path, _data) = fixture();
        let uri = format!("flickdash-media://localhost/{}", encoded(&path));
        assert_eq!(
            respond(&request(&uri, None), None).status(),
            StatusCode::FORBIDDEN
        );
        let outside = dir.path().join("..").join("inside.mp4");
        let outside_uri = format!("flickdash-media://localhost/{}", encoded(&outside));
        assert_eq!(
            respond(&request(&outside_uri, None), Some(&roots)).status(),
            StatusCode::BAD_REQUEST
        );
        let text = dir.path().join("notes.txt");
        std::fs::write(&text, b"hello").unwrap();
        let text_uri = format!("flickdash-media://localhost/{}", encoded(&text));
        assert_eq!(
            respond(&request(&text_uri, None), Some(&roots)).status(),
            StatusCode::FORBIDDEN
        );
        let mut other = AuthorizedRoots::new();
        let other_dir = tempfile::tempdir().unwrap();
        other.add_root(other_dir.path()).unwrap();
        assert_eq!(
            respond(&request(&uri, None), Some(&other)).status(),
            StatusCode::FORBIDDEN
        );
    }
}
