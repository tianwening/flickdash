//! Measures the recurring cost of the macOS directory-mtime polling watcher
//! at its configured 4096-directory cap.

use flickdash_platform::fs_watch::{snapshot_dir_mtimes, DEFAULT_MAX_WATCHED_DIRS};
use std::time::{Duration, Instant};

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn main() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().to_path_buf();
    for group in 0..16 {
        let group_dir = root.join(format!("g{group:02}"));
        std::fs::create_dir_all(&group_dir).unwrap();
        for leaf in 0..16 {
            let leaf_dir = group_dir.join(format!("l{leaf:02}"));
            std::fs::create_dir_all(&leaf_dir).unwrap();
            for sub in 0..15 {
                std::fs::create_dir_all(leaf_dir.join(format!("s{sub:02}"))).unwrap();
            }
        }
    }
    // 16 + 256 + 3840 = 4112 directories under the root; the snapshot is
    // capped at 4096 before the root's remaining children are visited.
    let roots = [root.clone()];
    let mut samples = Vec::new();
    let mut count = 0;
    for _ in 0..7 {
        let start = Instant::now();
        let snapshot = snapshot_dir_mtimes(&roots, &[], 6, DEFAULT_MAX_WATCHED_DIRS);
        samples.push(start.elapsed());
        count = snapshot.len();
    }
    let median = median(samples);
    println!(
        "{{\"directories\":{count},\"snapshot_ms\":{:.1}}}",
        median.as_secs_f64() * 1_000.0
    );
}
