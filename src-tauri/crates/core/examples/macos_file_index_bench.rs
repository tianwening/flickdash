//! macOS file-index benchmark for the authorized-directory pipeline.
//!
//! Compares the current `read_dir` + per-entry `lstat` lister with a
//! `getattrlistbulk` prototype on the same synthetic tree, and measures
//! incremental refresh and in-memory query latency.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macos_file_index_bench only runs on macOS");
}

#[cfg(target_os = "macos")]
fn main() {
    imp::run();
}

#[cfg(target_os = "macos")]
mod imp {
    use flickdash_core::files::{
        refresh_authorized_dirs_with, scan_authorized_dirs_with, AuthorizedRoots, DirLister,
        FileIndex, IgnoreRules, NativeDirEntry, ScanOptions,
    };
    use flickdash_core::fuzzy::Sensitivity;
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::time::{Duration, Instant};

    const ATTR_BIT_MAP_COUNT: u16 = 5;
    const ATTR_CMN_NAME: u32 = 0x0000_0001;
    const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
    const ATTR_CMN_MODTIME: u32 = 0x0000_0400;
    const ATTR_CMN_FILEID: u32 = 0x0200_0000;
    const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
    const ATTR_CMN_ERROR: u32 = 0x2000_0000;
    const ATTR_FILE_DATALENGTH: u32 = 0x0000_0200;
    const VDIR: u32 = 2;
    const VLNK: u32 = 5;
    const O_RDONLY: c_int = 0;
    const O_CLOEXEC: c_int = 0x0100_0000;

    #[repr(C)]
    struct AttrList {
        bitmapcount: u16,
        reserved: u16,
        commonattr: u32,
        volattr: u32,
        dirattr: u32,
        fileattr: u32,
        forkattr: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ReturnedAttrs {
        commonattr: u32,
        volattr: u32,
        dirattr: u32,
        fileattr: u32,
        forkattr: u32,
    }

    extern "C" {
        fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
        fn close(fd: c_int) -> c_int;
        fn getattrlistbulk(
            dirfd: c_int,
            attr_list: *mut AttrList,
            attr_buf: *mut c_void,
            attr_buf_size: usize,
            options: u64,
        ) -> c_int;
    }

    fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
        bytes
            .get(offset..offset + 4)
            .map(|slice| u32::from_ne_bytes(slice.try_into().unwrap()))
    }

    fn read_i32(bytes: &[u8], offset: usize) -> Option<i32> {
        bytes
            .get(offset..offset + 4)
            .map(|slice| i32::from_ne_bytes(slice.try_into().unwrap()))
    }

    fn read_u64(bytes: &[u8], offset: usize) -> Option<u64> {
        bytes
            .get(offset..offset + 8)
            .map(|slice| u64::from_ne_bytes(slice.try_into().unwrap()))
    }

    /// Prototype bulk enumerator: one syscall fills a 64 KiB buffer with
    /// name, type, size, mtime, and file ID for many entries at once.
    struct BulkLister;

    impl DirLister for BulkLister {
        fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>> {
            let c_path = CString::new(dir.as_os_str().as_bytes()).ok()?;
            // SAFETY: `c_path` is NUL-terminated and only read during `open`.
            let fd = unsafe { open(c_path.as_ptr(), O_RDONLY | O_CLOEXEC) };
            if fd < 0 {
                return None;
            }
            let mut attr_list = AttrList {
                bitmapcount: ATTR_BIT_MAP_COUNT,
                reserved: 0,
                commonattr: ATTR_CMN_RETURNED_ATTRS
                    | ATTR_CMN_NAME
                    | ATTR_CMN_OBJTYPE
                    | ATTR_CMN_MODTIME
                    | ATTR_CMN_FILEID,
                volattr: 0,
                dirattr: 0,
                fileattr: ATTR_FILE_DATALENGTH,
                forkattr: 0,
            };
            let mut buffer = vec![0u8; 64 * 1024];
            let mut entries = Vec::new();
            loop {
                // SAFETY: `fd` is an open directory and `buffer` is writable
                // for its full length for the duration of the call.
                let count = unsafe {
                    getattrlistbulk(
                        fd,
                        &mut attr_list,
                        buffer.as_mut_ptr().cast(),
                        buffer.len(),
                        0,
                    )
                };
                if count <= 0 {
                    break;
                }
                let mut offset = 0usize;
                for _ in 0..count {
                    let Some(length) = read_u32(&buffer, offset) else {
                        break;
                    };
                    let length = length as usize;
                    if length < 24 || offset + length > buffer.len() {
                        break;
                    }
                    let record = &buffer[offset..offset + length];
                    offset += length;
                    let Some(mut cursor) = (length >= 24).then_some(24) else {
                        continue;
                    };
                    let returned = ReturnedAttrs {
                        commonattr: read_u32(record, 4).unwrap_or(0),
                        volattr: read_u32(record, 8).unwrap_or(0),
                        dirattr: read_u32(record, 12).unwrap_or(0),
                        fileattr: read_u32(record, 16).unwrap_or(0),
                        forkattr: read_u32(record, 20).unwrap_or(0),
                    };
                    if returned.commonattr & ATTR_CMN_ERROR != 0 {
                        let error = read_u32(record, cursor).unwrap_or(0);
                        cursor += 4;
                        if error != 0 {
                            continue;
                        }
                    }
                    let mut name = String::new();
                    if returned.commonattr & ATTR_CMN_NAME != 0 {
                        let data_offset = read_i32(record, cursor).unwrap_or(0) as isize;
                        let name_length = read_u32(record, cursor + 4).unwrap_or(0) as usize;
                        let start = cursor as isize + data_offset;
                        if start >= 0
                            && name_length > 0
                            && (start as usize) + name_length <= record.len()
                        {
                            let raw = &record[start as usize..start as usize + name_length];
                            let raw = &raw[..raw.len().saturating_sub(1)];
                            name = String::from_utf8_lossy(raw).into_owned();
                        }
                        cursor += 8;
                    }
                    let mut obj_type = 0u32;
                    if returned.commonattr & ATTR_CMN_OBJTYPE != 0 {
                        obj_type = read_u32(record, cursor).unwrap_or(0);
                        cursor += 4;
                    }
                    let mut modified = None;
                    if returned.commonattr & ATTR_CMN_MODTIME != 0 {
                        modified = read_u64(record, cursor).map(|seconds| seconds as i64);
                        cursor += 16;
                    }
                    let mut file_id = None;
                    if returned.commonattr & ATTR_CMN_FILEID != 0 {
                        file_id = read_u64(record, cursor);
                        cursor += 8;
                    }
                    let is_dir = obj_type == VDIR;
                    let is_symlink = obj_type == VLNK;
                    let size = if !is_dir && !is_symlink {
                        if returned.fileattr & ATTR_FILE_DATALENGTH != 0 {
                            read_u64(record, cursor)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if name.is_empty() || name == "." || name == ".." {
                        continue;
                    }
                    entries.push(NativeDirEntry {
                        is_hidden: name.starts_with('.'),
                        name,
                        is_dir,
                        is_symlink,
                        size,
                        modified,
                        file_id,
                    });
                }
            }
            // SAFETY: `fd` was opened above and is closed exactly once.
            unsafe {
                close(fd);
            }
            Some(entries)
        }
    }

    fn median(mut values: Vec<Duration>) -> Duration {
        values.sort();
        values[values.len() / 2]
    }

    fn p95(mut values: Vec<Duration>) -> Duration {
        values.sort();
        values[(values.len() * 95 / 100).min(values.len() - 1)]
    }

    fn millis(duration: Duration) -> f64 {
        duration.as_secs_f64() * 1_000.0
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

    fn measure_full<L: DirLister>(
        roots: &AuthorizedRoots,
        rules: &IgnoreRules,
        options: &ScanOptions,
        lister: &L,
    ) -> (Duration, FileIndex) {
        let mut samples = Vec::new();
        let mut index = FileIndex::default();
        for _ in 0..3 {
            let start = Instant::now();
            index = scan_authorized_dirs_with(roots, rules, options, lister).index;
            samples.push(start.elapsed());
        }
        (median(samples), index)
    }

    fn measure_enumeration<L: DirLister>(root: &Path, lister: &L) -> Duration {
        let mut samples = Vec::new();
        for _ in 0..3 {
            let start = Instant::now();
            let mut queue = std::collections::VecDeque::from([root.to_path_buf()]);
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
            samples.push(start.elapsed());
        }
        median(samples)
    }

    pub fn run() {
        let total_files: usize = std::env::args()
            .nth(1)
            .and_then(|value| value.parse().ok())
            .unwrap_or(30_000);
        let groups = 15;
        let leaves_per_group = 10;
        let files_per_leaf = total_files / (groups * leaves_per_group);
        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let create_start = Instant::now();
        build_tree(&root, groups, leaves_per_group, files_per_leaf);
        let create_ms = millis(create_start.elapsed());

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root).unwrap();
        let rules = IgnoreRules::default_rules();
        let options = ScanOptions::default();
        let current = flickdash_core::files::StdDirLister;
        let bulk = BulkLister;

        // Warm the directory metadata cache once for both listers.
        let _ = scan_authorized_dirs_with(&roots, &rules, &options, &current);
        let current_enum = measure_enumeration(&root, &current);
        let bulk_enum = measure_enumeration(&root, &bulk);
        let (current_scan, index) = measure_full(&roots, &rules, &options, &current);
        let (bulk_scan, bulk_index) = measure_full(&roots, &rules, &options, &bulk);
        let same_entries = index == bulk_index;

        let leaf = root.join("g00").join("l000");
        let mut refresh_samples = Vec::new();
        let mut refresh_index = index.clone();
        for round in 0..5 {
            let name = format!("added-{round}.txt");
            std::fs::write(leaf.join(&name), b"x").unwrap();
            let start = Instant::now();
            let outcome = refresh_authorized_dirs_with(
                &refresh_index,
                &Default::default(),
                &roots,
                &rules,
                &options,
                std::slice::from_ref(&leaf),
                &current,
            );
            refresh_samples.push(start.elapsed());
            refresh_index = outcome.index;
        }

        let queries = [
            "f12345",
            "f00001",
            "g07",
            "l004",
            "f29999.txt",
            "f0",
            "f15",
            "f28",
        ];
        let mut query_samples = Vec::new();
        for round in 0..30 {
            let query = queries[round % queries.len()];
            let start = Instant::now();
            let hits = index.search(query, Sensitivity::Medium, 50);
            query_samples.push(start.elapsed());
            assert!(!hits.is_empty() || query.len() > 6);
        }

        println!(
            "{{\"entries\":{},\"create_ms\":{:.1},\"current_enum_ms\":{:.1},\"bulk_enum_ms\":{:.1},\"enum_speedup\":{:.2},\"current_scan_ms\":{:.1},\"bulk_scan_ms\":{:.1},\"scan_speedup\":{:.2},\"same_entries\":{},\"incremental_ms\":{:.1},\"query_p50_ms\":{:.3},\"query_p95_ms\":{:.3}}}",
            index.len(),
            create_ms,
            millis(current_enum),
            millis(bulk_enum),
            millis(current_enum) / millis(bulk_enum),
            millis(current_scan),
            millis(bulk_scan),
            millis(current_scan) / millis(bulk_scan),
            same_entries,
            millis(median(refresh_samples)),
            millis(median(query_samples.clone())),
            millis(p95(query_samples)),
        );
    }
}
