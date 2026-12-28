//! Searches only the authorized folders with the operating system's local
//! document index. This command returns paths, never indexed document text.

use crate::tools::{FileRow, Tools};
use flickdash_core::files::{
    authorized_document_hits, document_hit_matches_current_text, AuthorizedRoots,
};
use flickdash_platform::file_contents::{self, SearchError};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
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
fn search_scopes(roots: &AuthorizedRoots) -> Vec<PathBuf> {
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

#[tauri::command]
pub async fn file_content_search(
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
}
