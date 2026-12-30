//! Screenshot search over the authorized file index. OCR stays in memory and is
//! populated by a single worker while the screenshot view is being queried.

use crate::{state::AppState, tools::Tools};
use flickdash_core::files::{AuthorizedRoots, FileEntry};
use flickdash_platform::screenshot_ocr;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Manager, State};

const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_SNIPPET_CHARS: usize = 120;
const IDLE_TIMEOUT: Duration = Duration::from_secs(5);
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(30);
const INDEX_ERROR: &str = "error.files.index_unavailable";

#[derive(Default)]
pub(crate) struct ScreenshotIndex(Mutex<Index>);

#[derive(Default)]
struct Index {
    roots: AuthorizedRoots,
    generation: u64,
    discovered: Option<(u64, Instant)>,
    last_request: Option<Instant>,
    rows: Vec<Candidate>,
    ocr_available: bool,
    working: bool,
}

#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    bytes: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn from_metadata(metadata: &Metadata) -> Self {
        Self {
            bytes: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }
}

struct Candidate {
    name: String,
    folded_name: String,
    path: PathBuf,
    stamp: Stamp,
    ocr: Ocr,
}

#[derive(Default)]
enum Ocr {
    #[default]
    Pending,
    Complete(Option<Recognized>),
}

struct Recognized {
    text: String,
    folded: String,
}

impl Recognized {
    fn from_text(value: &str) -> Option<Self> {
        let text = value.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return None;
        }
        let folded = text.to_lowercase();
        Some(Self { text, folded })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreenshotRow {
    name: String,
    path: String,
    modified: Option<u64>,
    size: u64,
    match_text: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenshotSearchResult {
    rows: Vec<ScreenshotRow>,
    ocr_available: bool,
    indexing: bool,
}

#[derive(Clone, Copy)]
struct Refresh {
    generation: u64,
    discover: bool,
}

impl Index {
    fn begin(
        &mut self,
        roots: &AuthorizedRoots,
        revision: u64,
        file_index_refreshing: bool,
    ) -> Option<Refresh> {
        if &self.roots != roots {
            self.roots = roots.clone();
            self.generation = self.generation.wrapping_add(1);
            self.discovered = None;
            self.rows.clear();
        }
        self.last_request = Some(Instant::now());
        if roots.is_empty() || self.working || file_index_refreshing {
            return None;
        }
        let discover = match self.discovered {
            Some((previous, time)) => revision != previous || time.elapsed() >= DISCOVERY_INTERVAL,
            None => true,
        };
        if !discover
            && (!self.ocr_available || !self.rows.iter().any(|row| matches!(row.ocr, Ocr::Pending)))
        {
            return None;
        }
        self.working = true;
        Some(Refresh {
            generation: self.generation,
            discover,
        })
    }

    fn still_requested(&self, refresh: Refresh) -> bool {
        self.generation == refresh.generation
            && self
                .last_request
                .is_some_and(|last| last.elapsed() < IDLE_TIMEOUT)
    }

    fn replace_rows(&mut self, mut rows: Vec<Candidate>) {
        let mut previous: HashMap<_, _> = self
            .rows
            .drain(..)
            .map(|row| (row.path, (row.stamp, row.ocr)))
            .collect();
        for row in &mut rows {
            if let Some((stamp, ocr)) = previous.remove(&row.path) {
                if stamp == row.stamp {
                    row.ocr = ocr;
                }
            }
        }
        self.rows = rows;
    }

    fn search(&self, query: &str, file_index_refreshing: bool) -> ScreenshotSearchResult {
        let normalized = query
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let rows = self
            .rows
            .iter()
            .filter_map(|row| {
                let match_text = match &row.ocr {
                    Ocr::Complete(Some(text)) if !normalized.is_empty() => {
                        matching_excerpt(text, &normalized)
                    }
                    _ => None,
                };
                if !row.folded_name.contains(&normalized) && match_text.is_none() {
                    return None;
                }
                Some(ScreenshotRow {
                    name: row.name.clone(),
                    path: row.path.to_string_lossy().into_owned(),
                    modified: row
                        .stamp
                        .modified
                        .and_then(|modified| modified.duration_since(SystemTime::UNIX_EPOCH).ok())
                        .map(|duration| duration.as_secs()),
                    size: row.stamp.bytes,
                    match_text,
                })
            })
            .collect();
        ScreenshotSearchResult {
            rows,
            ocr_available: self.ocr_available,
            indexing: !self.roots.is_empty() && (self.working || file_index_refreshing),
        }
    }
}

pub(crate) fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ["png", "jpg", "jpeg"]
                .iter()
                .any(|supported| ext.eq_ignore_ascii_case(supported))
        })
}

fn name_marks_capture(path: &Path, name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "screenshot",
        "screen shot",
        "screen capture",
        "bildschirmfoto",
        "capture d’écran",
        "capture d'ecran",
        "captura de pantalla",
        "截屏",
        "截图",
        "螢幕快照",
        "屏幕快照",
        "螢幕截圖",
        "スクリーンショット",
    ];
    if PREFIXES.iter().any(|prefix| name.starts_with(prefix)) {
        return true;
    }
    const FOLDERS: &[&str] = &[
        "screenshots",
        "screen shots",
        "screen captures",
        "截图",
        "截屏",
        "屏幕截图",
        "螢幕擷取畫面",
        "スクリーンショット",
    ];
    path.parent().is_some_and(|parent| {
        parent.components().any(|component| {
            FOLDERS.contains(
                &component
                    .as_os_str()
                    .to_string_lossy()
                    .to_lowercase()
                    .as_str(),
            )
        })
    })
}

fn discover_rows(entries: Vec<FileEntry>, roots: &AuthorizedRoots) -> Vec<Candidate> {
    let mut rows: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| {
            let path = roots.validate(entry.path).ok()?;
            let name = path.file_name()?.to_str()?.to_owned();
            let folded_name = name.to_lowercase();
            if !name_marks_capture(&path, &folded_name)
                && !screenshot_ocr::has_capture_metadata(&path)
            {
                return None;
            }
            let metadata = fs::symlink_metadata(&path).ok()?;
            if !metadata.is_file() {
                return None;
            }
            Some(Candidate {
                name,
                folded_name,
                path,
                stamp: Stamp::from_metadata(&metadata),
                ocr: Ocr::Pending,
            })
        })
        .collect();
    rows.sort_unstable_by(|left, right| {
        right
            .stamp
            .modified
            .cmp(&left.stamp.modified)
            .then_with(|| left.path.cmp(&right.path))
    });
    rows.dedup_by(|left, right| left.path == right.path);
    rows
}

fn image_bytes(roots: &AuthorizedRoots, path: &Path, stamp: &Stamp) -> Option<Vec<u8>> {
    if stamp.bytes > MAX_IMAGE_BYTES {
        return None;
    }
    let path = roots.validate(path).ok()?;
    let file = screenshot_ocr::open_local_image(&path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file()
        || Stamp::from_metadata(&metadata) != *stamp
        || roots.validate(&path).ok()? != path
    {
        return None;
    }
    let mut buffer = Vec::with_capacity(stamp.bytes as usize);
    file.take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut buffer)
        .ok()?;
    (buffer.len() as u64 == stamp.bytes).then_some(buffer)
}

fn matching_excerpt(text: &Recognized, query: &str) -> Option<String> {
    let start = text.folded.find(query)?;
    let mut folded_cursor = 0;
    let mut char_at_match = 0usize;
    for character in text.text.chars() {
        folded_cursor += character.to_lowercase().map(char::len_utf8).sum::<usize>();
        if folded_cursor > start {
            break;
        }
        char_at_match += 1;
    }
    let offset = char_at_match.saturating_sub(25);
    let mut chars = text.text.chars().skip(offset);
    let mut excerpt = String::new();
    if offset > 0 {
        excerpt.push('…');
    }
    excerpt.extend(chars.by_ref().take(MAX_SNIPPET_CHARS));
    if chars.next().is_some() {
        excerpt.push('…');
    }
    Some(excerpt)
}

struct ReleaseWorker<'a>(&'a Mutex<Index>);

impl Drop for ReleaseWorker<'_> {
    fn drop(&mut self) {
        if let Ok(mut index) = self.0.lock() {
            index.working = false;
        }
    }
}

fn refresh_index(
    tools: &Tools,
    roots: &AuthorizedRoots,
    refresh: Refresh,
    data_dir: std::path::PathBuf,
) -> Result<(), String> {
    let _release = ReleaseWorker(&tools.screenshots.0);
    let engine = screenshot_ocr::Engine::detect();
    if refresh.discover {
        let (revision, entries) = tools.screenshot_index_candidates(&data_dir)?;
        let rows = discover_rows(entries, roots);
        let mut index = tools.screenshots.0.lock().map_err(|_| INDEX_ERROR)?;
        if !index.still_requested(refresh) {
            return Ok(());
        }
        index.discovered = Some((revision, Instant::now()));
        index.replace_rows(rows);
        index.ocr_available = engine.is_some();
    }
    let Some(engine) = engine else {
        tools
            .screenshots
            .0
            .lock()
            .map_err(|_| INDEX_ERROR)?
            .ocr_available = false;
        return Ok(());
    };
    let pending: Vec<_> = tools
        .screenshots
        .0
        .lock()
        .map_err(|_| INDEX_ERROR)?
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches!(row.ocr, Ocr::Pending))
        .map(|(position, row)| (position, row.path.clone(), row.stamp.clone()))
        .collect();
    for (position, path, stamp) in pending {
        if !tools
            .screenshots
            .0
            .lock()
            .map_err(|_| INDEX_ERROR)?
            .still_requested(refresh)
            || tools.authorized_file_roots()? != *roots
        {
            break;
        }
        let text = image_bytes(roots, &path, &stamp)
            .and_then(|bytes| engine.recognize(bytes))
            .and_then(|text| Recognized::from_text(&text));
        let mut index = tools.screenshots.0.lock().map_err(|_| INDEX_ERROR)?;
        if index.generation != refresh.generation {
            break;
        }
        if let Some(row) = index.rows.get_mut(position) {
            row.ocr = Ocr::Complete(text);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn screenshots_search(
    app: AppHandle,
    state: State<'_, AppState>,
    tools: State<'_, Tools>,
    query: String,
) -> Result<ScreenshotSearchResult, String> {
    let data_dir = state.data_dir.clone();
    let roots = tools.authorized_file_roots()?;
    let _ = tools.schedule_refresh_if_changed(state.data_dir.clone());
    let file_index_refreshing = tools.is_file_index_refreshing();
    let mut index = tools.screenshots.0.lock().map_err(|_| INDEX_ERROR)?;
    if let Some(refresh) = index.begin(&roots, tools.file_index_revision(), file_index_refreshing) {
        if std::thread::Builder::new()
            .name("flickdash-screenshot-ocr".into())
            .spawn(move || {
                let _ = refresh_index(&app.state::<Tools>(), &roots, refresh, data_dir);
            })
            .is_err()
        {
            index.working = false;
            return Err(INDEX_ERROR.into());
        }
    }
    Ok(index.search(&query, file_index_refreshing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name: &str, seconds: u64, ocr: Ocr) -> Candidate {
        Candidate {
            name: name.into(),
            folded_name: name.to_lowercase(),
            path: Path::new("/fixtures/Screenshots").join(name),
            stamp: Stamp {
                bytes: 24,
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
            },
            ocr,
        }
    }

    #[test]
    fn recognises_capture_names_and_folders_without_matching_ordinary_images() {
        assert!(is_supported_image(Path::new("Screenshot 12.PNG")));
        assert!(!is_supported_image(Path::new("Screenshot 12.svg")));
        assert!(name_marks_capture(
            Path::new("/fixtures/Screenshots/photo.png"),
            "photo.png"
        ));
        assert!(name_marks_capture(
            Path::new("/fixtures/图片/截图 12.png"),
            "截图 12.png"
        ));
        assert!(!name_marks_capture(
            Path::new("/fixtures/Documents/logo.png"),
            "logo.png"
        ));
    }

    #[test]
    fn finds_screenshot_names_and_text_and_reaches_the_last_hit() {
        let index = Index {
            rows: (0..100)
                .map(|id| {
                    candidate(
                        &format!("Screen {id}.png"),
                        1,
                        Ocr::Complete(Recognized::from_text(&format!("记录 PROJECT_{id}"))),
                    )
                })
                .collect(),
            ..Index::default()
        };
        let hits = index.search("project_", false).rows;
        assert_eq!(hits.len(), 100);
        assert_eq!(hits[99].name, "Screen 99.png");
        assert_eq!(hits[99].match_text.as_deref(), Some("记录 PROJECT_99"));
        assert_eq!(index.search("SCREEN 51.PNG", false).rows.len(), 1);
        assert!(index.search("no match", false).rows.is_empty());
    }

    #[test]
    fn reuses_only_unchanged_ocr_and_drops_revoked_rows() {
        let mut first = AuthorizedRoots::new();
        first.add_canonical_root("/fixtures");
        let mut index = Index {
            roots: first.clone(),
            rows: vec![
                candidate("a.png", 1, Ocr::Complete(Recognized::from_text("one"))),
                candidate("b.png", 1, Ocr::Complete(Recognized::from_text("two"))),
            ],
            ..Index::default()
        };
        index.replace_rows(vec![
            candidate("a.png", 1, Ocr::Pending),
            candidate("b.png", 2, Ocr::Pending),
        ]);
        assert_eq!(index.search("one", false).rows.len(), 1);
        assert!(index.search("two", false).rows.is_empty());
        assert!(index.begin(&AuthorizedRoots::new(), 0, false).is_none());
        assert!(index.search("", false).rows.is_empty());
    }
}
