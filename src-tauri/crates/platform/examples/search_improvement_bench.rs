//! Before/after benchmark for the three macOS file-search improvements:
//! directory enumeration, change watching, and document-content search.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("search_improvement_bench only runs on macOS");
}

#[cfg(target_os = "macos")]
fn main() {
    imp::run();
}

#[cfg(target_os = "macos")]
mod imp {
    use flickdash_core::files::{
        refresh_authorized_dirs_with, scan_authorized_dirs_with, AuthorizedRoots, DirLister,
        FileIndex, IgnoreRules, NativeDirEntry, ScanOptions, StdDirLister,
    };
    use flickdash_platform::file_contents;
    use flickdash_platform::fs_scan;
    use flickdash_platform::fs_watch::{
        has_dir_changes, snapshot_dir_mtimes, FsWatcher, DEFAULT_MAX_WATCHED_DIRS,
    };
    use std::collections::VecDeque;
    use std::path::Path;
    use std::process::Command;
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

    fn process_cpu_ms() -> f64 {
        // SAFETY: `getrusage` writes into the zeroed struct and has no aliasing
        // requirement on it.
        let usage = unsafe {
            let mut usage: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut usage);
            usage
        };
        let user = usage.ru_utime.tv_sec as f64 * 1_000.0 + usage.ru_utime.tv_usec as f64 / 1_000.0;
        let system =
            usage.ru_stime.tv_sec as f64 * 1_000.0 + usage.ru_stime.tv_usec as f64 / 1_000.0;
        user + system
    }

    fn build_tree(root: &Path, groups: usize, leaves_per_group: usize, files_per_leaf: usize) {
        for group in 0..groups {
            let group_dir = root.join(format!("g{group:02}"));
            std::fs::create_dir_all(&group_dir).unwrap();
            for leaf in 0..leaves_per_group {
                let leaf_dir = group_dir.join(format!("l{leaf:03}"));
                std::fs::create_dir_all(&leaf_dir).unwrap();
                for file in 0..files_per_leaf {
                    let index = (group * leaves_per_group + leaf) * files_per_leaf + file;
                    std::fs::write(leaf_dir.join(format!("f{index:05}.txt")), b"x").unwrap();
                }
            }
        }
    }

    fn build_watch_tree(root: &Path) {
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
    }

    fn measure_enumeration<L: DirLister>(root: &Path, lister: &L) -> Duration {
        let mut samples = Vec::new();
        for _ in 0..3 {
            let started = Instant::now();
            let mut queue = VecDeque::from([root.to_path_buf()]);
            let mut total = 0usize;
            while let Some(dir) = queue.pop_front() {
                let Some(entries) = lister.list_dir(&dir) else {
                    continue;
                };
                for entry in entries {
                    total += 1;
                    if entry.is_dir && !entry.is_symlink {
                        queue.push_back(dir.join(&entry.name));
                    }
                }
            }
            assert!(total > 0);
            samples.push(started.elapsed());
        }
        median(samples)
    }

    fn measure_scan<L: DirLister>(
        roots: &AuthorizedRoots,
        rules: &IgnoreRules,
        lister: &L,
    ) -> (Duration, FileIndex) {
        let mut samples = Vec::new();
        let mut index = FileIndex::default();
        for _ in 0..3 {
            let started = Instant::now();
            index = scan_authorized_dirs_with(roots, rules, &ScanOptions::default(), lister).index;
            samples.push(started.elapsed());
        }
        (median(samples), index)
    }

    fn measure_incremental<L: DirLister>(
        roots: &AuthorizedRoots,
        rules: &IgnoreRules,
        index: &FileIndex,
        lister: &L,
        leaf: &Path,
        prefix: &str,
    ) -> Duration {
        let mut index = index.clone();
        let mut samples = Vec::new();
        for round in 0..5 {
            std::fs::write(leaf.join(format!("{prefix}-{round}.txt")), b"x").unwrap();
            let started = Instant::now();
            let outcome = refresh_authorized_dirs_with(
                &index,
                &Default::default(),
                roots,
                rules,
                &ScanOptions::default(),
                std::slice::from_ref(&leaf.to_path_buf()),
                lister,
            );
            samples.push(started.elapsed());
            index = outcome.index;
        }
        median(samples)
    }

    fn run_enumeration_bench() -> String {
        let root_temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root_temp.path()).unwrap();
        build_tree(&root, 15, 10, 200);
        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root).unwrap();
        let rules = IgnoreRules::default_rules();
        let old_lister = StdDirLister;
        let new_lister = PlatformDirLister;

        let _ = scan_authorized_dirs_with(&roots, &rules, &ScanOptions::default(), &old_lister);
        let _ = scan_authorized_dirs_with(&roots, &rules, &ScanOptions::default(), &new_lister);
        let old_enum = measure_enumeration(&root, &old_lister);
        let new_enum = measure_enumeration(&root, &new_lister);
        let (old_scan, old_index) = measure_scan(&roots, &rules, &old_lister);
        let (new_scan, new_index) = measure_scan(&roots, &rules, &new_lister);
        let old_leaf = root.join("g00/l000");
        let new_leaf = root.join("g00/l001");
        let old_inc = measure_incremental(
            &roots,
            &rules,
            &old_index,
            &old_lister,
            &old_leaf,
            "old-added",
        );
        let new_inc = measure_incremental(
            &roots,
            &rules,
            &new_index,
            &new_lister,
            &new_leaf,
            "new-added",
        );
        format!(
            "{{\"entries\":{},\"old_enum_ms\":{:.1},\"new_enum_ms\":{:.1},\"enum_speedup\":{:.2},\"old_scan_ms\":{:.1},\"new_scan_ms\":{:.1},\"scan_speedup\":{:.2},\"same_entries\":{},\"old_incremental_ms\":{:.1},\"new_incremental_ms\":{:.1}}}",
            old_index.len(),
            millis(old_enum),
            millis(new_enum),
            millis(old_enum) / millis(new_enum).max(f64::EPSILON),
            millis(old_scan),
            millis(new_scan),
            millis(old_scan) / millis(new_scan).max(f64::EPSILON),
            old_index == new_index,
            millis(old_inc),
            millis(new_inc),
        )
    }

    fn run_watch_bench() -> String {
        let root_temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root_temp.path()).unwrap();
        build_watch_tree(&root);
        let roots_owned = [root.clone()];
        let roots = roots_owned.as_slice();

        let mut snapshot_samples = Vec::new();
        let mut dir_count = 0usize;
        for _ in 0..7 {
            let started = Instant::now();
            let snapshot = snapshot_dir_mtimes(roots, &[], 6, DEFAULT_MAX_WATCHED_DIRS);
            snapshot_samples.push(started.elapsed());
            dir_count = snapshot.len();
        }
        let snapshot_median = median(snapshot_samples);

        let mut previous = snapshot_dir_mtimes(roots, &[], 6, DEFAULT_MAX_WATCHED_DIRS);
        let old_cpu_before = process_cpu_ms();
        let old_wall = Instant::now();
        for _ in 0..3 {
            std::thread::sleep(Duration::from_secs(2));
            let current = snapshot_dir_mtimes(roots, &[], 6, DEFAULT_MAX_WATCHED_DIRS);
            previous = current;
        }
        let old_cpu = process_cpu_ms() - old_cpu_before;
        let old_window_ms = millis(old_wall.elapsed());
        assert!(!previous.is_empty());

        let leaf = root.join("g00/l00/s00");
        let old_latency_started = Instant::now();
        std::fs::create_dir_all(leaf.join("old-latency-change")).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        let after = snapshot_dir_mtimes(roots, &[], 6, DEFAULT_MAX_WATCHED_DIRS);
        assert!(has_dir_changes(&previous, &after));
        let old_latency = old_latency_started.elapsed();

        let watcher = FsWatcher::start(vec![root.clone()], Vec::new(), Duration::from_secs(2));
        for _ in 0..200 {
            if watcher.is_ready() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(watcher.is_ready());
        let _ = watcher.take_snapshot();

        let new_cpu_before = process_cpu_ms();
        let new_wall = Instant::now();
        std::thread::sleep(Duration::from_secs(6));
        let new_cpu = process_cpu_ms() - new_cpu_before;
        let new_window_ms = millis(new_wall.elapsed());

        let mut latency_samples = Vec::new();
        for round in 0..5 {
            let _ = watcher.take_snapshot();
            let trigger = leaf.join(format!("new-latency-{round}.txt"));
            let started = Instant::now();
            std::fs::write(&trigger, b"x").unwrap();
            let mut detected = false;
            for _ in 0..500 {
                let (dirty, changed, _, _) = watcher.take_snapshot();
                if dirty && changed.iter().any(|path| path.starts_with(&leaf)) {
                    detected = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(detected, "FSEvents did not report {trigger:?}");
            latency_samples.push(started.elapsed());
        }
        watcher.stop();
        let new_latency = median(latency_samples);

        format!(
            "{{\"directories\":{dir_count},\"old_snapshot_ms\":{:.1},\"old_cpu_ms\":{:.1},\"old_window_ms\":{:.1},\"new_cpu_ms\":{:.1},\"new_window_ms\":{:.1},\"old_worst_latency_ms\":{:.1},\"new_latency_ms\":{:.1},\"latency_speedup\":{:.1}}}",
            millis(snapshot_median),
            old_cpu,
            old_window_ms,
            new_cpu,
            new_window_ms,
            millis(old_latency),
            millis(new_latency),
            millis(old_latency) / millis(new_latency).max(f64::EPSILON),
        )
    }

    fn run_mdfind(expression: &str, root: &Path) -> (Duration, usize) {
        let started = Instant::now();
        let output = Command::new("/usr/bin/mdfind")
            .args(["-0", "-onlyin"])
            .arg(root)
            .arg(expression)
            .output()
            .unwrap();
        let elapsed = started.elapsed();
        let count = output
            .stdout
            .split(|byte| *byte == 0)
            .filter(|record| !record.is_empty())
            .count();
        (elapsed, count)
    }

    fn run_content_bench() -> String {
        let workspace = std::path::PathBuf::from("/Users/jerry/Project/flickdash");
        let query = "flickdash";
        let expression = "kMDItemTextContent == \"*flickdash*\"";
        let rounds = 4;

        let mut native_samples = Vec::new();
        let mut native_count = 0usize;
        for _ in 0..rounds {
            let started = Instant::now();
            let paths =
                file_contents::search(std::slice::from_ref(&workspace), query, || false).unwrap();
            native_samples.push(started.elapsed());
            native_count = paths.len();
        }
        let native_median = median(native_samples);

        let mut mdfind_samples = Vec::new();
        let mut mdfind_count = 0usize;
        for _ in 0..rounds {
            let (elapsed, count) = run_mdfind(expression, &workspace);
            mdfind_samples.push(elapsed);
            mdfind_count = count;
        }
        let mdfind_median = median(mdfind_samples);

        let (old_expr_elapsed, old_expr_count) =
            run_mdfind("kMDItemTextContent ==[cd] \"*flickdash*\"", &workspace);

        let empty_temp = tempfile::tempdir().unwrap();
        let empty_root = empty_temp.path().to_path_buf();
        let mut native_empty_samples = Vec::new();
        for _ in 0..5 {
            let started = Instant::now();
            let paths = file_contents::search(
                std::slice::from_ref(&empty_root),
                "flickdash-synthetic-no-match",
                || false,
            )
            .unwrap();
            assert!(paths.is_empty());
            native_empty_samples.push(started.elapsed());
        }
        let mut mdfind_empty_samples = Vec::new();
        for _ in 0..5 {
            let (elapsed, count) = run_mdfind(
                "kMDItemTextContent == \"*flickdash-synthetic-no-match*\"",
                &empty_root,
            );
            assert_eq!(count, 0);
            mdfind_empty_samples.push(elapsed);
        }

        let native_empty = median(native_empty_samples);
        let mdfind_empty = median(mdfind_empty_samples);
        format!(
            "{{\"workspace_native_ms\":{:.1},\"workspace_native_count\":{},\"workspace_mdfind_ms\":{:.1},\"workspace_mdfind_count\":{},\"old_expression_mdfind_ms\":{:.1},\"old_expression_mdfind_count\":{},\"empty_native_ms\":{:.1},\"empty_mdfind_ms\":{:.1},\"empty_speedup\":{:.2}}}",
            millis(native_median),
            native_count,
            millis(mdfind_median),
            mdfind_count,
            millis(old_expr_elapsed),
            old_expr_count,
            millis(native_empty),
            millis(mdfind_empty),
            millis(mdfind_empty) / millis(native_empty).max(f64::EPSILON),
        )
    }

    pub fn run() {
        let started = Instant::now();
        let enumeration = run_enumeration_bench();
        let watch = run_watch_bench();
        let content = run_content_bench();
        println!("{{\"enumeration\":{enumeration},\"watch\":{watch},\"content\":{content},\"total_ms\":{:.1}}}", millis(started.elapsed()));
    }
}
