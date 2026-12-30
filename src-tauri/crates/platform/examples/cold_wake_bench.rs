//! Measures cold wake of the name index: SQLite snapshot load + FileIndex
//! rebuild, and the binary snapshot fast path once available.

use flickdash_core::files::{FileEntry, FileIndex};
use flickdash_core::fuzzy::Sensitivity;
use flickdash_core::store::Store;
use std::time::{Duration, Instant};

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn percentile(sorted: &[Duration], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let index = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    millis(sorted[index])
}

fn synthetic_entries(count: usize) -> Vec<FileEntry> {
    (0..count)
        .map(|index| {
            let name = format!("file-{index:06}.txt");
            FileEntry {
                name,
                path: std::path::PathBuf::from(format!(
                    "/Users/test/workspace/project-{:02}/module-{:03}/file-{index:06}.txt",
                    index % 20,
                    (index / 20) % 100
                )),
                is_dir: false,
                size: Some(index as u64),
                modified: Some(1_700_000_000 + index as i64),
                depth: 3,
            }
        })
        .collect()
}

fn requested_entries() -> usize {
    std::env::args()
        .nth(1)
        .and_then(|raw| raw.parse::<usize>().ok())
        .filter(|count| *count > 0)
        .unwrap_or(100_000)
}

fn main() {
    let entry_count = requested_entries();
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("flickdash.sqlite3");
    let entries = synthetic_entries(entry_count);
    let build_started = Instant::now();
    let saved_index = FileIndex::new(entries.clone());
    let build_ms = millis(build_started.elapsed());
    let save_started = Instant::now();
    let generation = {
        let store = Store::open(&db_path).unwrap();
        store.save_file_index(&entries).unwrap();
        store.file_index_generation().unwrap()
    };
    let save_ms = millis(save_started.elapsed());

    let snapshot_started = Instant::now();
    {
        let store = Store::open(&db_path).unwrap();
        store.save_cached_file_index(generation, &saved_index);
    }
    let snapshot_save_ms = millis(snapshot_started.elapsed());
    let snapshot_bytes = std::fs::metadata(temp.path().join("file_index_snapshot.bin"))
        .map(|meta| meta.len())
        .unwrap_or(0);

    let mut sqlite_load_samples = Vec::new();
    let mut sqlite_build_samples = Vec::new();
    let mut sqlite_total_samples = Vec::new();
    let mut snapshot_load_samples = Vec::new();
    let mut snapshot_total_samples = Vec::new();
    for _ in 0..5 {
        let total_started = Instant::now();
        let store = Store::open(&db_path).unwrap();
        let load_started = Instant::now();
        let loaded = store.load_file_index().unwrap();
        sqlite_load_samples.push(load_started.elapsed());
        let build_started = Instant::now();
        let index = FileIndex::new(loaded);
        sqlite_build_samples.push(build_started.elapsed());
        sqlite_total_samples.push(total_started.elapsed());
        assert_eq!(index.len(), entry_count);

        let snapshot_total_started = Instant::now();
        let store = Store::open(&db_path).unwrap();
        let snapshot_load_started = Instant::now();
        let cached = store.load_cached_file_index().unwrap();
        snapshot_load_samples.push(snapshot_load_started.elapsed());
        snapshot_total_samples.push(snapshot_total_started.elapsed());
        assert_eq!(cached.len(), entry_count);
        assert_eq!(
            cached.search("report", Sensitivity::Medium, 8).len(),
            index.search("report", Sensitivity::Medium, 8).len()
        );
    }
    for samples in [
        &mut sqlite_load_samples,
        &mut sqlite_build_samples,
        &mut sqlite_total_samples,
        &mut snapshot_load_samples,
        &mut snapshot_total_samples,
    ] {
        samples.sort();
    }
    println!(
        "{{\"entries\":{entry_count},\"index_build_ms\":{build_ms:.1},\"sqlite_save_ms\":{save_ms:.1},\"sqlite_load_p50_ms\":{:.1},\"sqlite_load_p95_ms\":{:.1},\"index_build_p50_ms\":{:.1},\"index_build_p95_ms\":{:.1},\"sqlite_total_p50_ms\":{:.1},\"sqlite_total_p95_ms\":{:.1},\"snapshot_bytes\":{snapshot_bytes},\"snapshot_save_ms\":{snapshot_save_ms:.1},\"snapshot_load_p50_ms\":{:.1},\"snapshot_load_p95_ms\":{:.1},\"snapshot_total_p50_ms\":{:.1},\"snapshot_total_p95_ms\":{:.1}}}",
        percentile(&sqlite_load_samples, 0.5),
        percentile(&sqlite_load_samples, 0.95),
        percentile(&sqlite_build_samples, 0.5),
        percentile(&sqlite_build_samples, 0.95),
        percentile(&sqlite_total_samples, 0.5),
        percentile(&sqlite_total_samples, 0.95),
        percentile(&snapshot_load_samples, 0.5),
        percentile(&snapshot_load_samples, 0.95),
        percentile(&snapshot_total_samples, 0.5),
        percentile(&snapshot_total_samples, 0.95),
    );
}
