//! Measures incremental refresh latency for the slotted FileIndex.
//!
//! Compares the in-place worker path (`plan` + `apply_incremental` on a
//! uniquely owned `Arc<FileIndex>`) with the clone-and-return wrapper, and
//! measures single-entry updates on a 100k-entry in-memory index.

use flickdash_core::files::{
    plan_authorized_dirs_refresh, refresh_authorized_dirs_with, scan_authorized_dirs_with,
    AuthorizedRoots, DirLister, FileEntry, FileIndex, IgnoreRules, NativeDirEntry, ScanOptions,
    StdDirLister,
};
use flickdash_platform::fs_scan;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct PlatformDirLister;

impl DirLister for PlatformDirLister {
    fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>> {
        fs_scan::list_dir_fast(dir).map(|entries| {
            entries
                .into_iter()
                .map(|entry| NativeDirEntry {
                    name: entry.name,
                    is_dir: entry.is_dir,
                    is_symlink: entry.is_symlink,
                    is_hidden: entry.is_hidden,
                    size: entry.size,
                    modified: entry.modified,
                    file_id: entry.file_id,
                })
                .collect()
        })
    }

    fn dir_file_id(&self, dir: &Path) -> Option<u64> {
        fs_scan::directory_file_id(dir)
    }
}

fn median(mut values: Vec<Duration>) -> Duration {
    values.sort();
    values[values.len() / 2]
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

fn build_tree(root: &Path, files_per_leaf: usize) {
    for group in 0..15 {
        let group_dir = root.join(format!("g{group:02}"));
        std::fs::create_dir_all(&group_dir).unwrap();
        for leaf in 0..10 {
            let leaf_dir = group_dir.join(format!("l{leaf:03}"));
            std::fs::create_dir_all(&leaf_dir).unwrap();
            for file in 0..files_per_leaf {
                let index = (group * 10 + leaf) * files_per_leaf + file;
                std::fs::write(leaf_dir.join(format!("f{index:05}.txt")), b"x").unwrap();
            }
        }
    }
}

fn main() {
    let temp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(temp.path()).unwrap();
    build_tree(&root, 200);
    let leaf = root.join("g00/l000");
    let options = ScanOptions::default();
    let rules = IgnoreRules::default_rules();
    let mut roots = AuthorizedRoots::new();
    roots.add_root(&root).unwrap();
    let lister = PlatformDirLister;

    let initial = scan_authorized_dirs_with(&roots, &rules, &options, &lister);
    let entries = initial.index.len();

    // In-place worker path: plan against a snapshot, drop it, then mutate the
    // uniquely owned index during the commit step.
    let mut memory = Arc::new(initial.index.clone());
    let mut in_place_samples = Vec::new();
    for round in 0..5 {
        std::fs::write(leaf.join(format!("inplace-{round}.txt")), b"x").unwrap();
        let started = Instant::now();
        let snapshot = Arc::clone(&memory);
        let (outcome, truncated) = plan_authorized_dirs_refresh(
            &snapshot,
            &initial.dir_ids,
            &roots,
            &rules,
            &options,
            std::slice::from_ref(&leaf),
            &lister,
        );
        drop(snapshot);
        assert_eq!(Arc::strong_count(&memory), 1);
        Arc::make_mut(&mut memory).apply_incremental(
            &outcome.removed_paths,
            &outcome.upserted_entries,
            truncated,
        );
        in_place_samples.push(started.elapsed());
        assert!(memory
            .find(&leaf.join(format!("inplace-{round}.txt")))
            .is_some());
    }

    // Clone-and-return wrapper still used by tests and non-worker callers.
    let mut wrapper_index = initial.index.clone();
    let mut wrapper_samples = Vec::new();
    for round in 0..5 {
        std::fs::write(leaf.join(format!("wrapper-{round}.txt")), b"x").unwrap();
        let started = Instant::now();
        let outcome = refresh_authorized_dirs_with(
            &wrapper_index,
            &initial.dir_ids,
            &roots,
            &rules,
            &options,
            std::slice::from_ref(&leaf),
            &StdDirLister,
        );
        wrapper_samples.push(started.elapsed());
        wrapper_index = outcome.index;
    }

    // 100k-entry in-memory index: single upsert + single delete per round.
    let synthetic: Vec<FileEntry> = (0..100_000)
        .map(|index| FileEntry {
            name: format!("file-{index:06}.txt"),
            path: std::path::PathBuf::from(format!("/Users/test/workspace/file-{index:06}.txt")),
            is_dir: false,
            size: Some(index as u64),
            modified: Some(index as i64),
            depth: 2,
        })
        .collect();
    let build_started = Instant::now();
    let mut big = FileIndex::new(synthetic.clone());
    let build_100k_ms = millis(build_started.elapsed());
    let mut single_update = Vec::new();
    for round in 0..20 {
        let started = Instant::now();
        let removed = vec![std::path::PathBuf::from(format!(
            "/Users/test/workspace/file-{:06}.txt",
            round
        ))];
        let upserted = vec![FileEntry {
            name: format!("added-{round:02}.md"),
            path: std::path::PathBuf::from(format!("/Users/test/workspace/added-{round:02}.md")),
            is_dir: false,
            size: Some(99),
            modified: Some(9_999 + round as i64),
            depth: 2,
        }];
        big.apply_incremental(&removed, &upserted, false);
        single_update.push(started.elapsed());
        assert!(
            big.search("9999", flickdash_core::fuzzy::Sensitivity::Medium, 10)
                .len()
                <= 10
        );
    }
    assert_eq!(big.len(), 100_000);
    assert!(big
        .search("file-000100", flickdash_core::fuzzy::Sensitivity::Medium, 5)
        .iter()
        .any(|hit| hit.entry.path.ends_with("file-000100.txt")));

    println!(
        "{{\"entries\":{},\"inplace_refresh_ms\":{:.2},\"wrapper_refresh_ms\":{:.2},\"build_100k_ms\":{:.1},\"apply_100k_update_ms\":{:.3},\"apply_100k_delete_ms\":{:.3},\"compacted_100k_len\":{}}}",
        entries,
        millis(median(in_place_samples)),
        millis(median(wrapper_samples)),
        build_100k_ms,
        millis(median(single_update.clone())),
        millis(median(single_update)),
        big.len(),
    );
}
