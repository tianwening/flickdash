//! Baseline/after benchmark for name search on a 100k-entry index.

use flickdash_core::files::FileEntry;
use flickdash_core::files::FileIndex;
use flickdash_core::fuzzy::Sensitivity;
use std::time::{Duration, Instant};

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
            let depth = 3;
            let name = format!("{word}-{index:06}.rs");
            let path = format!("/Users/test/project/{group}/module{sub:02}/{name}");
            FileEntry {
                name,
                path: std::path::PathBuf::from(path),
                is_dir: false,
                size: Some((index % 9_000) as u64),
                modified: Some(1_700_000_000 + (index as i64 * 37) % 100_000),
                depth,
            }
        })
        .collect()
}

fn measure<F: FnMut() -> usize>(rounds: usize, mut run: F) -> (f64, f64, usize) {
    let mut samples = Vec::with_capacity(rounds);
    let mut found = 0usize;
    for _ in 0..rounds {
        let started = Instant::now();
        found = run();
        samples.push(started.elapsed());
    }
    samples.sort();
    (
        millis(percentile(&samples, 0.5)),
        millis(percentile(&samples, 0.95)),
        found,
    )
}

fn main() {
    let entries = synthetic_entries(100_000);
    let build_started = Instant::now();
    let index = FileIndex::new(entries);
    let build_ms = millis(build_started.elapsed());
    let len = index.len();

    let mut results = Vec::new();
    let cases: [(&str, &str, usize); 10] = [
        ("preview_short_a", "a", 8),
        ("preview_short_fn", "fn", 8),
        ("preview_substring_report", "report", 8),
        ("preview_common_doc", "doc", 8),
        ("preview_code_identifier", "search-worker", 8),
        ("full_short_a", "a", len),
        ("full_short_fn", "fn", len),
        ("full_substring_report", "report", len),
        ("full_common_doc", "doc", len),
        ("full_code_identifier", "search-worker", len),
    ];
    for (label, query, limit) in cases {
        let (p50, p95, found) =
            measure(15, || index.search(query, Sensitivity::Medium, limit).len());
        results.push(format!(
            "\"{label}\":{{\"query\":\"{query}\",\"limit\":{limit},\"found\":{found},\"p50_ms\":{p50:.2},\"p95_ms\":{p95:.2}}}"
        ));
    }
    let (recent8_p50, recent8_p95, recent8_found) = measure(15, || index.recent(8).len());
    results.push(format!(
        "\"recent_preview\":{{\"found\":{recent8_found},\"p50_ms\":{recent8_p50:.2},\"p95_ms\":{recent8_p95:.2}}}"
    ));
    let (recent_all_p50, recent_all_p95, recent_all_found) =
        measure(5, || index.recent_matching(len, |_, _, _| true).len());
    results.push(format!(
        "\"recent_file_page\":{{\"found\":{recent_all_found},\"p50_ms\":{recent_all_p50:.2},\"p95_ms\":{recent_all_p95:.2}}}"
    ));
    println!(
        "{{\"entries\":{},\"build_ms\":{build_ms:.1},\"memory_bytes\":{},\"cases\":{{{}}}}}",
        len,
        index.estimated_memory_bytes(),
        results.join(",")
    );
}
