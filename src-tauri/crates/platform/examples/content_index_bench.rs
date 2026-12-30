//! Measures the local FTS5 content index: extraction + build cost, on-disk
//! size, and query latency for ASCII, CJK, code identifiers and short terms.

use flickdash_core::content_index::{self, ContentDocument, ContentStore};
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

fn main() {
    let temp = tempfile::tempdir().unwrap();
    let docs_dir = temp.path().join("docs");
    std::fs::create_dir_all(&docs_dir).unwrap();
    let doc_count = 2_000usize;
    let mut total_source_bytes = 0u64;
    for index in 0..doc_count {
        let mut body = String::new();
        for line in 0..40 {
            body.push_str(&format!(
                "paragraph {line} of document {index} discussing workspace indexing and local search performance. "
            ));
        }
        if index % 50 == 0 {
            body.push_str("Quarterly Revenue Report needle-token.\n");
        }
        if index % 100 == 0 {
            body.push_str("季度报告 与 检索 设计。\n");
        }
        if index % 77 == 0 {
            body.push_str("fn search_files(path: &Path) -> bool { true }\n");
        }
        let path = docs_dir.join(format!("doc-{index:05}.txt"));
        std::fs::write(&path, &body).unwrap();
        total_source_bytes += body.len() as u64;
    }

    let db_path = temp.path().join("content_index.sqlite3");
    let started = Instant::now();
    let store = ContentStore::open(&db_path).unwrap();
    let mut batch = Vec::with_capacity(64);
    for index in 0..doc_count {
        let path = docs_dir.join(format!("doc-{index:05}.txt"));
        let body = content_index::extract_text(&path).unwrap_or_default();
        batch.push(ContentDocument {
            path: path.to_string_lossy().into_owned(),
            mtime: index as i64,
            size: std::fs::metadata(&path)
                .map(|m| m.len() as i64)
                .unwrap_or(0),
            body,
        });
        if batch.len() == 64 {
            store.upsert_batch(&batch).unwrap();
            batch.clear();
        }
    }
    if !batch.is_empty() {
        store.upsert_batch(&batch).unwrap();
    }
    let build_ms = millis(started.elapsed());
    let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);

    let queries = [
        ("ascii_substring", "revenue"),
        ("cjk_trigram", "季度报"),
        ("cjk_two_char", "报告"),
        ("ascii_short_fallback", "fn"),
        ("code_identifier", "search_files"),
        ("unique_doc", "document 1999"),
    ];
    let mut query_json = Vec::new();
    for (label, query) in queries {
        let mut samples = Vec::new();
        let mut hits = 0usize;
        for _ in 0..25 {
            let started = Instant::now();
            let result = store.query(query, 500).unwrap();
            samples.push(started.elapsed());
            hits = result.len();
        }
        samples.sort();
        query_json.push(format!(
            "\"{label}\":{{\"query\":\"{query}\",\"hits\":{hits},\"p50_ms\":{:.3},\"p95_ms\":{:.3}}}",
            millis(percentile(&samples, 0.5)),
            millis(percentile(&samples, 0.95)),
        ));
    }

    // Metadata-only diff scan cost (used by a full sync to decide what needs
    // re-extraction).
    let started = Instant::now();
    let metadata = store.metadata().unwrap();
    let metadata_ms = millis(started.elapsed());

    let mut reopen_samples = Vec::new();
    for _ in 0..25 {
        let started = Instant::now();
        let reopened = ContentStore::open(&db_path).unwrap();
        let _ = reopened.query("revenue", 500).unwrap();
        reopen_samples.push(started.elapsed());
    }
    reopen_samples.sort();

    let queries_json = format!("{{{}}}", query_json.join(","));
    println!(
        "{{\"documents\":{},\"indexed_docs\":{},\"source_bytes\":{},\"db_bytes\":{},\"build_ms\":{:.1},\"docs_per_sec\":{:.0},\"metadata_ms\":{:.2},\"reopen_query_p50_ms\":{:.2},\"reopen_query_p95_ms\":{:.2},\"queries\":{}}}",
        doc_count,
        metadata.len(),
        total_source_bytes,
        db_bytes,
        build_ms,
        doc_count as f64 / (build_ms / 1_000.0),
        metadata_ms,
        millis(percentile(&reopen_samples, 0.5)),
        millis(percentile(&reopen_samples, 0.95)),
        queries_json,
    );
}
