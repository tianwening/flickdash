//! Video cover thumbnails with bounded memory and disk caches.
//!
//! Decoding a cover frame is comparatively expensive (tens to hundreds of
//! milliseconds on macOS), and the same file is seen again and again while
//! navigating to it. Each generated JPEG is therefore kept in a small memory
//! LRU and in `<data_dir>/video-posters/`, keyed by canonical path plus the
//! file's size and modification time. A changed file gets a new key and is
//! generated again; unchanged files never touch the media stack twice.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use flickdash_platform::thumbnails::{fit_within, Thumbnail};
use image::codecs::jpeg::JpegEncoder;
use tauri::Manager;

use crate::preview_media;
use crate::state::AppState;
use crate::tools::Tools;

/// Longest edge of a stored cover. The sidebar preview is roughly 330 px
/// wide, so 480 px stays clear on a retina display without bloating the cache.
pub const THUMBNAIL_MAX_EDGE: u32 = 480;

const JPEG_QUALITY: u8 = 78;
const CACHE_VERSION: &str = "v1";
const CACHE_DIR: &str = "video-posters";

const MEMORY_MAX_ENTRIES: usize = 128;
const MEMORY_MAX_BYTES: usize = 8 * 1024 * 1024;
const DISK_MAX_ENTRIES: usize = 2_000;
const DISK_MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_POSTER_JPEG_BYTES: usize = 512 * 1024;
const NEGATIVE_TTL: Duration = Duration::from_secs(5 * 60);
const NEGATIVE_MAX_ENTRIES: usize = 256;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static MEMORY_CACHE: Mutex<Option<MemoryCache>> = Mutex::new(None);
static NEGATIVE_CACHE: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);
static GENERATE_LOCK: Mutex<()> = Mutex::new(());

struct MemoryCache {
    order: VecDeque<String>,
    entries: HashMap<String, Arc<str>>,
    bytes: usize,
    max_entries: usize,
    max_bytes: usize,
}

impl MemoryCache {
    fn with_limits(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            order: VecDeque::new(),
            entries: HashMap::new(),
            bytes: 0,
            max_entries,
            max_bytes,
        }
    }

    fn get(&mut self, key: &str) -> Option<Arc<str>> {
        let value = self.entries.get(key)?.clone();
        if let Some(position) = self.order.iter().position(|item| item == key) {
            self.order.remove(position);
        }
        self.order.push_back(key.to_string());
        Some(value)
    }

    fn insert(&mut self, key: String, value: Arc<str>) {
        if let Some(previous) = self.entries.insert(key.clone(), value.clone()) {
            self.bytes = self.bytes.saturating_sub(previous.len());
            if let Some(position) = self.order.iter().position(|item| item == &key) {
                self.order.remove(position);
            }
        }
        self.order.push_back(key);
        self.bytes = self.bytes.saturating_add(value.len());
        self.evict();
    }

    fn evict(&mut self) {
        while self.order.len() > self.max_entries || self.bytes > self.max_bytes {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(value) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(value.len());
            }
        }
    }
}

fn memory_get(key: &str) -> Option<Arc<str>> {
    let mut guard = MEMORY_CACHE.lock().ok()?;
    guard
        .get_or_insert_with(|| MemoryCache::with_limits(MEMORY_MAX_ENTRIES, MEMORY_MAX_BYTES))
        .get(key)
}

fn memory_insert(key: String, value: Arc<str>) {
    let Ok(mut guard) = MEMORY_CACHE.lock() else {
        return;
    };
    guard
        .get_or_insert_with(|| MemoryCache::with_limits(MEMORY_MAX_ENTRIES, MEMORY_MAX_BYTES))
        .insert(key, value);
}

fn negative_hit(key: &str) -> bool {
    let Ok(mut guard) = NEGATIVE_CACHE.lock() else {
        return false;
    };
    let failures = guard.get_or_insert_with(HashMap::new);
    match failures.get(key) {
        Some(at) if at.elapsed() < NEGATIVE_TTL => true,
        Some(_) => {
            failures.remove(key);
            false
        }
        None => false,
    }
}

fn remember_failure(key: String) {
    let Ok(mut guard) = NEGATIVE_CACHE.lock() else {
        return;
    };
    let failures = guard.get_or_insert_with(HashMap::new);
    failures.retain(|_, at| at.elapsed() < NEGATIVE_TTL);
    if failures.len() >= NEGATIVE_MAX_ENTRIES {
        if let Some(first) = failures.keys().next().cloned() {
            failures.remove(&first);
        }
    }
    failures.insert(key, Instant::now());
}

fn fnv1a(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64 ^ seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Identifies one version of one file. The mtime and size make edits
/// invalidate the entry without reading the video itself.
pub fn cache_key(path: &Path, len: u64, modified_ns: u128) -> String {
    let text = path.to_string_lossy();
    let mut material = Vec::with_capacity(CACHE_VERSION.len() + text.len() + 32);
    material.extend_from_slice(CACHE_VERSION.as_bytes());
    material.push(0);
    material.extend_from_slice(text.as_bytes());
    material.push(0);
    material.extend_from_slice(&len.to_le_bytes());
    material.extend_from_slice(&modified_ns.to_le_bytes());
    format!(
        "{:016x}{:016x}",
        fnv1a(&material, 0),
        fnv1a(&material, 0x9e37_79b9_7f4a_7c15)
    )
}

fn file_signature(path: &Path) -> Option<(u64, u128)> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let len = metadata.len();
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    Some((len, modified))
}

fn poster_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(CACHE_DIR)
}

fn poster_file(data_dir: &Path, key: &str) -> PathBuf {
    poster_dir(data_dir).join(format!("{key}.jpg"))
}

fn looks_like_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8
}

fn data_url(bytes: &[u8]) -> Arc<str> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Arc::from(format!("data:image/jpeg;base64,{encoded}").into_boxed_str())
}

fn read_disk(data_dir: &Path, key: &str) -> Option<Arc<str>> {
    let bytes = fs::read(poster_file(data_dir, key)).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_POSTER_JPEG_BYTES || !looks_like_jpeg(&bytes) {
        return None;
    }
    Some(data_url(&bytes))
}

fn write_disk(data_dir: &Path, key: &str, bytes: &[u8]) {
    if bytes.is_empty() || bytes.len() > MAX_POSTER_JPEG_BYTES || !looks_like_jpeg(bytes) {
        return;
    }
    let dir = poster_dir(data_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!(
        "{key}.jpg.tmp-{}-{sequence}",
        std::process::id()
    ));
    if fs::write(&temp, bytes).is_err() {
        let _ = fs::remove_file(&temp);
        return;
    }
    let target = dir.join(format!("{key}.jpg"));
    if fs::rename(&temp, &target).is_err() {
        let _ = fs::remove_file(&temp);
        return;
    }
    prune_disk_cache_with(&dir, key, DISK_MAX_ENTRIES, DISK_MAX_BYTES);
}

fn prune_disk_cache_with(dir: &Path, keep_key: &str, max_entries: usize, max_bytes: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let keep_name = format!("{keep_key}.jpg");
    let mut items: Vec<(SystemTime, u64, PathBuf, String)> = Vec::new();
    let mut total_bytes = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
        else {
            continue;
        };
        if !name.ends_with(".jpg") && !name.contains(".jpg.tmp-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let len = metadata.len();
        total_bytes = total_bytes.saturating_add(len);
        items.push((modified, len, path, name));
    }
    if items.len() <= max_entries && total_bytes <= max_bytes {
        return;
    }
    items.sort_by_key(|(modified, _, _, _)| *modified);
    let mut remaining = items.len();
    for (_, len, path, name) in items {
        if remaining <= max_entries && total_bytes <= max_bytes {
            break;
        }
        if name == keep_name {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            remaining = remaining.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
        }
    }
}

fn rgba_to_rgb(thumbnail: &Thumbnail, width: u32, height: u32) -> Option<Vec<u8>> {
    if thumbnail.width == width && thumbnail.height == height {
        if thumbnail.rgba.len() != (width as usize).checked_mul(height as usize)?.checked_mul(4)? {
            return None;
        }
        let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
        for pixel in thumbnail.rgba.chunks_exact(4) {
            rgb.extend_from_slice(&pixel[..3]);
        }
        return Some(rgb);
    }
    let source = image::RgbaImage::from_raw(
        thumbnail.width,
        thumbnail.height,
        thumbnail.rgba.clone(),
    )?;
    let resized = image::imageops::resize(
        &source,
        width,
        height,
        image::imageops::FilterType::Triangle,
    );
    let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
    for pixel in resized.pixels() {
        rgb.extend_from_slice(&pixel.0[..3]);
    }
    Some(rgb)
}

fn encode_jpeg(thumbnail: &Thumbnail) -> Option<Vec<u8>> {
    let (width, height) = fit_within(thumbnail.width, thumbnail.height, THUMBNAIL_MAX_EDGE)?;
    let rgb = rgba_to_rgb(thumbnail, width, height)?;
    let mut jpeg = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut jpeg, JPEG_QUALITY);
    encoder
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .ok()?;
    if jpeg.is_empty() || jpeg.len() > MAX_POSTER_JPEG_BYTES {
        return None;
    }
    Some(jpeg)
}

fn generate_jpeg(canonical: &Path) -> Option<Vec<u8>> {
    let thumbnail = flickdash_platform::thumbnails::video_thumbnail(canonical, THUMBNAIL_MAX_EDGE)?;
    encode_jpeg(&thumbnail)
}

fn resolve_with(
    data_dir: &Path,
    canonical: &Path,
    len: u64,
    modified_ns: u128,
    generate: impl FnOnce(&Path) -> Option<Vec<u8>>,
) -> Option<String> {
    let key = cache_key(canonical, len, modified_ns);
    if let Some(hit) = memory_get(&key) {
        return Some(hit.to_string());
    }
    if negative_hit(&key) {
        return None;
    }
    if let Some(url) = read_disk(data_dir, &key) {
        memory_insert(key, url.clone());
        return Some(url.to_string());
    }
    let _guard = GENERATE_LOCK.lock().ok()?;
    // Another request may have generated this exact key while this one waited
    // for the single generation slot.
    if let Some(hit) = memory_get(&key) {
        return Some(hit.to_string());
    }
    if negative_hit(&key) {
        return None;
    }
    if let Some(url) = read_disk(data_dir, &key) {
        memory_insert(key, url.clone());
        return Some(url.to_string());
    }
    let Some(jpeg) = generate(canonical) else {
        remember_failure(key);
        return None;
    };
    write_disk(data_dir, &key, &jpeg);
    let url = data_url(&jpeg);
    memory_insert(key, url.clone());
    Some(url.to_string())
}

fn resolve_poster(data_dir: &Path, canonical: &Path) -> Option<String> {
    let (len, modified_ns) = file_signature(canonical)?;
    resolve_with(data_dir, canonical, len, modified_ns, generate_jpeg)
}

/// Returns a JPEG data URL for the cover frame of an authorized video file.
///
/// `None` lets the video element paint its own first frame as a fallback.
#[tauri::command]
pub async fn file_video_poster(
    app: tauri::AppHandle,
    path: String,
) -> Result<Option<String>, String> {
    let target = PathBuf::from(&path);
    if path.trim().is_empty()
        || !target.is_absolute()
        || flickdash_core::files::has_parent_traversal(&target)
    {
        return Err("error.target.not_absolute".into());
    }
    if !preview_media::is_video_path(&target) {
        return Ok(None);
    }
    let roots = match app.state::<Tools>().authorized_file_roots() {
        Ok(roots) => roots,
        Err(_) => return Ok(None),
    };
    let Ok(canonical) = roots.validate(&target) else {
        return Ok(None);
    };
    let data_dir = app.state::<AppState>().data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || resolve_poster(&data_dir, &canonical))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn thumbnail(width: u32, height: u32) -> Thumbnail {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&[
                    (x * 17) as u8,
                    (y * 13) as u8,
                    ((x + y) * 7) as u8,
                    255,
                ]);
            }
        }
        Thumbnail {
            width,
            height,
            rgba,
        }
    }

    fn valid_jpeg() -> Vec<u8> {
        encode_jpeg(&thumbnail(32, 18)).expect("jpeg")
    }

    #[test]
    fn cache_key_changes_with_size_or_modification_time() {
        let path = Path::new("/tmp/clip.mp4");
        let base = cache_key(path, 100, 1_000);
        assert_eq!(base.len(), 32);
        assert_ne!(base, cache_key(path, 101, 1_000));
        assert_ne!(base, cache_key(path, 100, 1_001));
        assert_ne!(base, cache_key(Path::new("/tmp/other.mp4"), 100, 1_000));
    }

    #[test]
    fn encodes_a_bounded_rgb_jpeg_from_rgba() {
        let jpeg = valid_jpeg();
        assert!(looks_like_jpeg(&jpeg));
        assert!(jpeg.len() < MAX_POSTER_JPEG_BYTES);
        let decoded = image::load_from_memory(&jpeg).expect("decode");
        assert_eq!(decoded.width(), 32);
        assert_eq!(decoded.height(), 18);
    }

    #[test]
    fn downsizes_large_frames_and_rejects_broken_pixels() {
        let large = thumbnail(960, 540);
        let jpeg = encode_jpeg(&large).expect("jpeg");
        let decoded = image::load_from_memory(&jpeg).expect("decode");
        assert_eq!(
            (decoded.width(), decoded.height()),
            (THUMBNAIL_MAX_EDGE, THUMBNAIL_MAX_EDGE * 9 / 16)
        );
        let broken = Thumbnail {
            width: 4,
            height: 4,
            rgba: vec![0; 10],
        };
        assert!(encode_jpeg(&broken).is_none());
        assert!(encode_jpeg(&Thumbnail {
            width: 0,
            height: 0,
            rgba: Vec::new(),
        })
        .is_none());
    }

    #[test]
    fn memory_cache_evicts_least_recently_used_entries_and_bytes() {
        let mut cache = MemoryCache::with_limits(2, 64);
        cache.insert("a".into(), Arc::from("aaaa"));
        cache.insert("b".into(), Arc::from("bbbb"));
        assert!(cache.get("a").is_some());
        cache.insert("c".into(), Arc::from("cccc"));
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert!(cache.get("c").is_some());

        let mut bounded = MemoryCache::with_limits(10, 8);
        bounded.insert("a".into(), Arc::from("12345"));
        bounded.insert("b".into(), Arc::from("12345"));
        assert!(bounded.get("a").is_none());
        assert!(bounded.get("b").is_some());
        assert!(bounded.bytes <= 8);
    }

    #[test]
    fn first_request_generates_then_memory_serves_repeated_requests() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        let video = dir.path().join("clip.mp4");
        fs::write(&video, b"video").unwrap();
        let calls = AtomicUsize::new(0);
        let first = resolve_with(&data_dir, &video, 5, 42, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Some(valid_jpeg())
        })
        .expect("poster");
        assert!(first.starts_with("data:image/jpeg;base64,"));
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        let second = resolve_with(&data_dir, &video, 5, 42, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            None
        })
        .expect("memory hit");
        assert_eq!(second, first);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn disk_cache_survives_a_memory_miss_and_rejects_corrupt_files() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        let video = dir.path().join("clip.mp4");
        fs::write(&video, b"video").unwrap();
        let key = cache_key(&video, 5, 42);
        let calls = AtomicUsize::new(0);
        let url = resolve_with(&data_dir, &video, 5, 42, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Some(valid_jpeg())
        })
        .expect("generated");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let bytes = fs::read(poster_file(&data_dir, &key)).expect("disk file");
        assert!(looks_like_jpeg(&bytes));

        // A second key with only a disk entry must not invoke the generator.
        let other = dir.path().join("other.mp4");
        fs::write(&other, b"other").unwrap();
        let other_key = cache_key(&other, 5, 7);
        write_disk(&data_dir, &other_key, &bytes);
        let disk_url = resolve_with(&data_dir, &other, 5, 7, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            None
        })
        .expect("disk hit");
        assert!(disk_url.starts_with("data:image/jpeg;base64,"));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert_eq!(resolve_with(&data_dir, &video, 5, 42, |_| None).as_deref(), Some(url.as_str()));

        // A corrupt cache file is ignored and regenerated.
        let broken = dir.path().join("broken.mp4");
        fs::write(&broken, b"broken").unwrap();
        let broken_key = cache_key(&broken, 6, 9);
        fs::create_dir_all(poster_dir(&data_dir)).unwrap();
        fs::write(poster_file(&data_dir, &broken_key), b"not a jpeg").unwrap();
        let regenerated = resolve_with(&data_dir, &broken, 6, 9, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Some(valid_jpeg())
        });
        assert!(regenerated.is_some());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn failures_are_remembered_then_forgotten_when_the_file_changes() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        let video = dir.path().join("clip.mp4");
        fs::write(&video, b"video").unwrap();
        let calls = AtomicUsize::new(0);
        assert!(resolve_with(&data_dir, &video, 5, 100, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            None
        })
        .is_none());
        assert!(resolve_with(&data_dir, &video, 5, 100, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            None
        })
        .is_none());
        assert_eq!(calls.load(Ordering::Relaxed), 1);

        // A changed mtime produces a new key and tries again.
        assert!(resolve_with(&data_dir, &video, 5, 101, |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Some(valid_jpeg())
        })
        .is_some());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn disk_cache_prunes_old_entries_but_keeps_the_fresh_one() {
        let dir = tempfile::tempdir().unwrap();
        let cache_dir = dir.path().join("video-posters");
        fs::create_dir_all(&cache_dir).unwrap();
        for index in 0..5 {
            fs::write(cache_dir.join(format!("k{index}.jpg")), vec![0u8; 16]).unwrap();
        }
        prune_disk_cache_with(&cache_dir, "k4", 3, 1024);
        let remaining: Vec<String> = fs::read_dir(&cache_dir)
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.ends_with(".jpg"))
            .collect();
        assert!(remaining.len() <= 3);
        assert!(remaining.iter().any(|name| name == "k4.jpg"));

        let fresh = dir.path().join("fresh");
        fs::create_dir_all(&fresh).unwrap();
        for index in 0..3 {
            fs::write(fresh.join(format!("b{index}.jpg")), vec![0u8; 100]).unwrap();
        }
        prune_disk_cache_with(&fresh, "b0", 10, 150);
        let kept: Vec<String> = fs::read_dir(&fresh)
            .unwrap()
            .flatten()
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        assert!(kept.iter().any(|name| name == "b0.jpg"));
        assert!(kept.len() < 3);
    }
}
