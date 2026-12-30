//! Searches only the authorized folders with the operating system's local
//! document index. This command returns paths, never indexed document text.

use crate::file_content_index::CONTENT_INDEX_DB;
use crate::state::AppState;
use crate::tools::{FileRow, Tools};
use flickdash_core::content_index::{self, ContentStore};
use flickdash_core::files::{
    authorized_document_hits, document_hit_matches_current_text, AuthorizedRoots,
};
use flickdash_platform::file_contents::{self, SearchError};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Manager;
use tauri::State;

const MAX_QUERY_BYTES: usize = 2048;
const RECHECK_TIMEOUT: Duration = Duration::from_secs(2);
static LATEST_QUERY: AtomicU64 = AtomicU64::new(0);
static SEARCH: Mutex<()> = Mutex::new(());

fn prepare_query(query: &str) -> Result<String, &'static str> {
    if query.len() > MAX_QUERY_BYTES {
        return Err("error.file_content.query_too_long");
    }
    let without_control = query.replace(char::is_control, " ");
    Ok(without_control
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" "))
}

/// A descendant is already covered by the nearest searched root. It still
/// participates separately in result authorization and ignore rules below.
pub(crate) fn search_scopes(roots: &AuthorizedRoots) -> Vec<PathBuf> {
    let roots = roots.roots();
    roots
        .iter()
        .filter(|candidate| {
            candidate.is_absolute()
                && !roots
                    .iter()
                    .any(|other| *candidate != other && candidate.starts_with(other))
        })
        .cloned()
        .collect()
}

/// Serves a content query from the local FTS index when it is complete for
/// the current roots. Returns `None` when the index is unavailable or not yet
/// built, so the caller falls back to the operating system search.
fn local_content_hits(
    data_dir: &std::path::Path,
    roots: &AuthorizedRoots,
    rules: &flickdash_core::files::IgnoreRules,
    query: &str,
    cancelled: &impl Fn() -> bool,
) -> Option<Vec<FileRow>> {
    const MAX_LOCAL_HITS: usize = 20_000;
    if !crate::file_content_index::content_index_enabled() {
        return None;
    }
    let store = ContentStore::open(&data_dir.join(CONTENT_INDEX_DB)).ok()?;
    let state = store.state().ok()?;
    let scopes = search_scopes(roots);
    let signature = content_index::scope_signature(&scopes);
    if !state.complete || state.signature != signature {
        return None;
    }
    let hits = store.query(query, MAX_LOCAL_HITS).ok()?;
    let metadata: HashMap<PathBuf, (i64, i64)> = hits
        .iter()
        .map(|hit| (PathBuf::from(&hit.path), (hit.mtime, hit.size)))
        .collect();
    let paths: Vec<PathBuf> = hits
        .into_iter()
        .map(|hit| PathBuf::from(hit.path))
        .collect();
    let candidates = authorized_document_hits(roots, rules, paths, cancelled);
    let mut rows = Vec::with_capacity(candidates.len());
    for entry in candidates {
        if cancelled() {
            return Some(Vec::new());
        }
        let Some(&(mtime, size)) = metadata.get(&entry.path) else {
            continue;
        };
        // If the file index observed a newer mtime or size than the indexed
        // body, the delta reindex is still pending; skip the stale hit until
        // it catches up.
        if entry.modified != Some(mtime) || entry.size != Some(size.max(0) as u64) {
            continue;
        }
        rows.push(FileRow::from_entry(entry));
    }
    Some(rows)
}

#[cfg(any(target_os = "windows", test))]
fn is_pdf_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case("pdf"))
}

#[cfg(any(target_os = "windows", test))]
fn dedup_path_key(path: &str) -> String {
    if cfg!(target_os = "windows") {
        path.to_ascii_lowercase()
    } else {
        path.to_string()
    }
}

#[cfg(any(target_os = "windows", test))]
fn merge_document_rows(local_rows: Vec<FileRow>, pdf_rows: Vec<FileRow>) -> Vec<FileRow> {
    let mut seen: std::collections::HashSet<String> = local_rows
        .iter()
        .map(|row| dedup_path_key(&row.path))
        .collect();
    let mut merged = local_rows;
    for row in pdf_rows {
        if seen.insert(dedup_path_key(&row.path)) {
            merged.push(row);
        }
    }
    merged
}

#[tauri::command]
pub async fn file_content_search(
    app: tauri::AppHandle,
    tools: State<'_, Tools>,
    query: String,
) -> Result<Vec<FileRow>, String> {
    let query_id = LATEST_QUERY.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let query = prepare_query(&query)?;
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let roots = tools.authorized_file_roots()?;
    if roots.is_empty() {
        return Err("files.error.permissionDenied".into());
    }
    let snapshot = roots.clone();
    let rules = tools.file_ignore_rules()?;
    #[cfg(target_os = "windows")]
    let pdf_probe = tools.pdf_presence_probe();
    let data_dir = app.state::<AppState>().data_dir.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        // The newest request stops the old subprocess. Waiting callers can
        // also skip starting their process after a newer request arrives.
        let cancelled = || LATEST_QUERY.load(Ordering::SeqCst) != query_id;
        if cancelled() {
            return Ok(Vec::new());
        }
        let _search = SEARCH
            .lock()
            .map_err(|_| "error.file_content.unavailable")?;
        if cancelled() {
            return Ok(Vec::new());
        }
        if let Some(rows) = local_content_hits(&data_dir, &snapshot, &rules, &query, &cancelled) {
            #[cfg(target_os = "windows")]
            if pdf_probe.may_contain_pdfs() {
                let pdf_rows = match file_contents::search_pdfs(
                    &search_scopes(&snapshot),
                    &query,
                    cancelled,
                ) {
                    Ok(paths) => {
                        let candidates =
                            authorized_document_hits(&snapshot, &rules, paths, cancelled);
                        let lowercase_query = query.to_lowercase();
                        candidates
                            .into_iter()
                            .filter(|entry| {
                                is_pdf_path(&entry.path)
                                    && document_hit_matches_current_text(entry, &lowercase_query)
                            })
                            .map(FileRow::from_entry)
                            .collect()
                    }
                    Err(SearchError::Cancelled) => return Ok(Vec::new()),
                    Err(
                        SearchError::Unavailable | SearchError::TimedOut | SearchError::TooBroad,
                    ) => Vec::new(),
                };
                return Ok(merge_document_rows(rows, pdf_rows));
            }
            return Ok(rows);
        }
        let paths = match file_contents::search(&search_scopes(&snapshot), &query, cancelled) {
            Ok(paths) => paths,
            Err(SearchError::Cancelled) => return Ok(Vec::new()),
            Err(SearchError::Unavailable) => return Err("error.file_content.unavailable"),
            Err(SearchError::TimedOut) => return Err("error.file_content.timeout"),
            Err(SearchError::TooBroad) => return Err("error.file_content.too_broad"),
        };
        let candidates = authorized_document_hits(&snapshot, &rules, paths, cancelled);
        let lowercase_query = query.to_lowercase();
        let deadline = Instant::now() + RECHECK_TIMEOUT;
        let mut rows = Vec::new();
        for entry in candidates {
            if cancelled() {
                return Ok(Vec::new());
            }
            if Instant::now() >= deadline {
                return Err("error.file_content.timeout");
            }
            if document_hit_matches_current_text(&entry, &lowercase_query) {
                rows.push(FileRow::from_entry(entry));
            }
        }
        Ok(rows)
    })
    .await
    .map_err(|_| "error.file_content.unavailable")??;
    if LATEST_QUERY.load(Ordering::SeqCst) != query_id || tools.authorized_file_roots()? != roots {
        return Ok(Vec::new());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_document_terms_and_rejects_oversized_queries() {
        assert_eq!(prepare_query("  报告\n Δ\0A\t  "), Ok("报告 Δ A".into()));
        assert_eq!(
            prepare_query(&"x".repeat(MAX_QUERY_BYTES + 1)),
            Err("error.file_content.query_too_long")
        );
    }

    #[test]
    fn nested_permission_roots_do_not_repeat_native_queries() {
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let docs = fixture.join("docs");
        let other = fixture.join("other");
        let mut roots = AuthorizedRoots::new();
        roots.add_canonical_root(docs.join("nested"));
        roots.add_canonical_root(&docs);
        roots.add_canonical_root(&other);
        roots.add_canonical_root("relative");
        assert_eq!(search_scopes(&roots), [docs, other]);
    }

    #[test]
    fn local_content_index_serves_fresh_hits_and_falls_back_when_incomplete() {
        use flickdash_core::content_index::{
            normalize_body, scope_signature, ContentDocument, ContentState,
        };
        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let file = root.join("notes.txt");
        std::fs::write(&file, "Quarterly revenue needle").unwrap();
        let metadata = std::fs::metadata(&file).unwrap();
        let modified = metadata
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root).unwrap();
        let rules = flickdash_core::files::IgnoreRules::default_rules();
        let store = ContentStore::open(&temp.path().join(CONTENT_INDEX_DB)).unwrap();
        store
            .upsert_batch(&[ContentDocument {
                path: file.to_string_lossy().into_owned(),
                mtime: modified,
                size: metadata.len() as i64,
                body: normalize_body("Quarterly revenue needle"),
            }])
            .unwrap();
        let signature = scope_signature(&search_scopes(&roots));
        store
            .set_state(&ContentState {
                signature: signature.clone(),
                complete: true,
            })
            .unwrap();

        let rows = local_content_hits(temp.path(), &roots, &rules, "needle", &|| false)
            .expect("complete index should serve the query");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "notes.txt");
        assert_eq!(
            local_content_hits(temp.path(), &roots, &rules, "missing", &|| false)
                .unwrap()
                .len(),
            0
        );

        // A stale stored metadata entry is skipped rather than returned.
        store
            .upsert_batch(&[ContentDocument {
                path: file.to_string_lossy().into_owned(),
                mtime: modified - 10,
                size: metadata.len() as i64,
                body: normalize_body("Quarterly revenue needle"),
            }])
            .unwrap();
        assert_eq!(
            local_content_hits(temp.path(), &roots, &rules, "needle", &|| false)
                .unwrap()
                .len(),
            0
        );

        // Incomplete or signature-mismatched state falls back to the caller.
        store
            .set_state(&ContentState {
                signature,
                complete: false,
            })
            .unwrap();
        assert!(local_content_hits(temp.path(), &roots, &rules, "needle", &|| false).is_none());
    }

    #[test]
    fn merges_pdf_supplement_rows_without_duplicates() {
        let row = |path: &str, name: &str| FileRow {
            name: name.to_string(),
            path: path.to_string(),
            subtitle: "/root".to_string(),
            is_dir: false,
            size: Some(10),
            modified: Some(1),
            depth: 1,
        };
        assert!(is_pdf_path(std::path::Path::new("C:\\Docs\\Report.PDF")));
        assert!(!is_pdf_path(std::path::Path::new("C:\\Docs\\notes.txt")));
        let merged = merge_document_rows(
            vec![row("/root/notes.txt", "notes.txt")],
            vec![
                row("/root/notes.txt", "notes.txt"),
                row("/root/report.pdf", "report.pdf"),
            ],
        );
        assert_eq!(
            merged
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["notes.txt", "report.pdf"]
        );
    }
}
