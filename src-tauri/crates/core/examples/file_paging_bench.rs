//! Release benchmark for file search paging on a 100k-entry index.
//!
//! Compares the first page (full filtered ranking plus one page of rows) with
//! continuation pages (slice a saved slot list and materialize one page). The
//! serialized page mirrors the `FileSearchPage` IPC shape so the payload size
//! reflects what the WebView receives.

use flickdash_core::files::{FileEntry, FileIndex};
use flickdash_core::fuzzy::Sensitivity;
use serde::Serialize;
use std::time::{Duration, Instant};

const PAGE: usize = 100;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    name: String,
    path: String,
    is_dir: bool,
    subtitle: String,
    size: Option<u64>,
    modified: Option<i64>,
    depth: usize,
}

impl Row {
    fn from_entry(entry: FileEntry) -> Self {
        Self {
            subtitle: entry.subtitle(56),
            name: entry.name,
            path: entry.path.to_string_lossy().into_owned(),
            is_dir: entry.is_dir,
            size: entry.size,
            modified: entry.modified,
            depth: entry.depth,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    rows: Vec<Row>,
    total: usize,
    next_cursor: Option<String>,
    revision: u64,
    stale: bool,
}

fn page_from_slots(index: &FileIndex, slots: &[u32], total: usize, offset: usize) -> Page {
    let end = total.min(offset.saturating_add(PAGE));
    let rows = slots[offset.min(total)..end]
        .iter()
        .filter_map(|slot| index.entry_at_slot(*slot as usize))
        .map(Row::from_entry)
        .collect::<Vec<_>>();
    let next_cursor = if end < total {
        Some(format!("v1.1.{end}"))
    } else {
        None
    };
    Page {
        rows,
        total,
        next_cursor,
        revision: 1,
        stale: false,
    }
}

fn percentile(sorted: &[Duration], fraction: f64) -> Duration {
    if sorted.is_empty() {
        return Duration::ZERO;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index]
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn synthetic_entries(count: usize) -> Vec<FileEntry> {
    let groups = ["src", "docs", "tests", "assets", "packages"];
    let words = [
        "report", "main", "index", "config", "search", "file", "notes", "design", "readme", "data",
        "model", "view", "engine", "cache", "worker", "bridge",
    ];
    (0..count)
        .map(|index| {
            let group = groups[index % groups.len()];
            let word = words[(index / groups.len()) % words.len()];
            let sub = (index / (groups.len() * words.len())) % 40;
            let name = format!("{word}-{index:06}.rs");
            let path = format!("/Users/test/project/{group}/module{sub:02}/{name}");
            FileEntry {
                name,
                path: std::path::PathBuf::from(path),
                is_dir: false,
                size: Some((index % 9_000) as u64),
                modified: Some(1_700_000_000 + (index as i64 * 37) % 100_000),
                depth: 3,
            }
        })
        .collect()
}

fn measure<F: FnMut() -> Page>(rounds: usize, mut run: F) -> (f64, f64, usize) {
    let mut samples = Vec::with_capacity(rounds);
    let mut payload = 0usize;
    for _ in 0..rounds {
        let started = Instant::now();
        let page = run();
        samples.push(started.elapsed());
        payload = serde_json::to_string(&page).expect("page serializes").len();
    }
    samples.sort();
    (
        millis(percentile(&samples, 0.5)),
        millis(percentile(&samples, 0.95)),
        payload,
    )
}

fn requested_entries() -> usize {
    std::env::args()
        .nth(1)
        .and_then(|raw| raw.parse::<usize>().ok())
        .filter(|count| *count >= PAGE)
        .unwrap_or(100_000)
}

fn main() {
    let entry_count = requested_entries();
    let entries = synthetic_entries(entry_count);
    let build_started = Instant::now();
    let index = FileIndex::new(entries);
    let build_ms = millis(build_started.elapsed());
    let total = index.len();

    let mut cases = Vec::new();
    let recent_slots = index.recent_slots_cancellable(|_, _, _| true, || false);
    let slots_bytes = std::mem::size_of_val(recent_slots.as_slice());

    let queries: [(&str, &str); 3] = [
        ("query_report_first_page", "report"),
        ("query_short_a_first_page", "a"),
        ("query_narrow_first_page", "worker"),
    ];
    for (label, query) in queries {
        let (p50, p95, payload) = measure(10, || {
            let slots = index.search_slots_cancellable(
                query,
                Sensitivity::Medium,
                |_, _, _| true,
                || false,
            );
            let total = slots.len();
            let page = page_from_slots(&index, &slots, total, 0);
            assert!(page.rows.len() <= PAGE);
            page
        });
        let matches = index
            .search_slots_cancellable(query, Sensitivity::Medium, |_, _, _| true, || false)
            .len();
        cases.push(format!(
            "\"{label}\":{{\"query\":\"{query}\",\"matches\":{matches},\"p50_ms\":{p50:.2},\"p95_ms\":{p95:.2},\"payload_bytes\":{payload}}}"
        ));
    }

    let (recent_p50, recent_p95, recent_payload) = measure(10, || {
        let slots = index.recent_slots_cancellable(|_, _, _| true, || false);
        let total = slots.len();
        page_from_slots(&index, &slots, total, 0)
    });
    cases.insert(
        0,
        format!(
            "\"recent_first_page\":{{\"matches\":{total},\"p50_ms\":{recent_p50:.2},\"p95_ms\":{recent_p95:.2},\"payload_bytes\":{recent_payload}}}"
        ),
    );

    let offsets = [
        PAGE,
        1_000.min(total.saturating_sub(PAGE)),
        total / 2,
        total.saturating_sub(PAGE),
    ];
    let mut pages = Vec::new();
    let mut continuation_samples = Vec::new();
    for offset in offsets {
        let started = Instant::now();
        let page = page_from_slots(&index, &recent_slots, total, offset);
        continuation_samples.push(started.elapsed());
        pages.push(page);
    }
    continuation_samples.sort();
    let continuation_payload = serde_json::to_string(&pages)
        .expect("pages serialize")
        .len()
        / pages.len();

    let rounds = 20;
    let traversal_started = Instant::now();
    let mut page_samples = Vec::with_capacity(rounds);
    let mut rows = 0usize;
    for page_index in 0..rounds {
        let started = Instant::now();
        let page = page_from_slots(&index, &recent_slots, total, page_index * PAGE);
        page_samples.push(started.elapsed());
        rows += page.rows.len();
    }
    let traversal_ms = millis(traversal_started.elapsed());
    page_samples.sort();
    cases.push(format!(
        "\"continuation_page\":{{\"samples\":{},\"p50_ms\":{:.2},\"p95_ms\":{:.2},\"payload_bytes\":{continuation_payload}}}",
        continuation_samples.len(),
        millis(percentile(&continuation_samples, 0.5)),
        millis(percentile(&continuation_samples, 0.95)),
    ));
    cases.push(format!(
        "\"traversal_20_pages\":{{\"pages\":{rounds},\"rows\":{rows},\"total_ms\":{traversal_ms:.2},\"p50_ms\":{:.2},\"p95_ms\":{:.2}}}",
        millis(percentile(&page_samples, 0.5)),
        millis(percentile(&page_samples, 0.95)),
    ));

    println!(
        "{{\"entries\":{total},\"build_ms\":{build_ms:.1},\"slots_bytes\":{slots_bytes},\"index_bytes\":{},\"cases\":{{{}}}}}",
        index.estimated_memory_bytes(),
        cases.join(",")
    );
}
