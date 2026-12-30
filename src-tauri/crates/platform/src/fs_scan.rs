//! Fast platform directory enumeration, directory file IDs, and background I/O
//! scheduling helpers for file indexing.

use std::path::Path;

/// One direct child returned by a platform directory listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformDirEntry {
    pub name: String,
    pub is_dir: bool,
    /// True for symlinks and non-cloud reparse points (such as Windows
    /// junctions) that should not be recursively entered.
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    /// Optional filesystem identifier (on Windows NTFS, the 64-bit File
    /// Reference Number used by the USN change journal).
    pub file_id: Option<u64>,
}

/// RAII guard that lowers the current thread's CPU/I/O priority during a
/// background directory scan on Windows and restores it on drop.
pub struct BackgroundPriorityGuard {
    #[cfg(target_os = "windows")]
    spinning: bool,
    #[cfg(target_os = "windows")]
    active: bool,
}

impl BackgroundPriorityGuard {
    pub fn enter(spinning: bool) -> Self {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
                THREAD_PRIORITY_BELOW_NORMAL,
            };
            let mode = if spinning {
                THREAD_MODE_BACKGROUND_BEGIN
            } else {
                THREAD_PRIORITY_BELOW_NORMAL
            };
            // SAFETY: Adjusts only the calling worker thread's priority and
            // pairs with restoration in Drop when it succeeds.
            let active = unsafe { SetThreadPriority(GetCurrentThread(), mode) }.is_ok();
            Self { spinning, active }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = spinning;
            Self {}
        }
    }
}

impl Drop for BackgroundPriorityGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        if self.active {
            use windows::Win32::System::Threading::{
                GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_END,
                THREAD_PRIORITY_NORMAL,
            };
            let mode = if self.spinning {
                THREAD_MODE_BACKGROUND_END
            } else {
                THREAD_PRIORITY_NORMAL
            };
            // SAFETY: Restores the calling thread's priority changed in `enter`.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), mode);
            }
        }
    }
}

/// Windows FILETIME epoch offset (100ns ticks between 1601-01-01 and 1970-01-01).
#[cfg(any(target_os = "windows", test))]
const WINDOWS_TO_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

#[cfg(any(target_os = "windows", test))]
const FILE_ATTR_HIDDEN: u32 = 0x0000_0002;
#[cfg(any(target_os = "windows", test))]
const FILE_ATTR_DIRECTORY: u32 = 0x0000_0010;
#[cfg(any(target_os = "windows", test))]
const FILE_ATTR_REPARSE_POINT: u32 = 0x0000_0400;

/// Matches the Windows Cloud Files API placeholder reparse tag family
/// (`IO_REPARSE_TAG_CLOUD` and its 16 subtypes: `0x9000_001A` .. `0x9000_F01A`).
///
/// Deliberately excludes `0x9000_1018` (Windows Sandbox container images) and
/// symlinks/junctions so cloud-synced folders like OneDrive can be indexed
/// safely without descending into junctions or leaking kernel handles.
#[cfg(any(target_os = "windows", test))]
pub fn is_cloud_placeholder_reparse_tag(tag: u32) -> bool {
    const IO_REPARSE_TAG_CLOUD: u32 = 0x9000_001A;
    const SUBTYPE_BITS: u32 = 0x0000_F000;
    (tag & !SUBTYPE_BITS) == IO_REPARSE_TAG_CLOUD
}

/// Returns true when `dir` is Windows Sandbox's container base image folder
/// (`%ProgramData%\Microsoft\Windows\Containers`). Opening folders inside it
/// can leak kernel handles in `wcifs.sys`, so scanning skips descending into it.
#[cfg(any(target_os = "windows", test))]
pub fn is_windows_sandbox_containers(dir: &Path, program_data: Option<&str>) -> bool {
    let raw = dir.to_string_lossy();
    let stripped = raw
        .strip_prefix(r"\\?\")
        .unwrap_or(raw.as_ref())
        .trim_end_matches(['\\', '/'])
        .replace('/', "\\")
        .to_ascii_lowercase();
    match program_data.filter(|value| !value.trim().is_empty()) {
        Some(root) => {
            let base = root
                .trim_end_matches(['\\', '/'])
                .replace('/', "\\")
                .to_ascii_lowercase();
            stripped == format!(r"{base}\microsoft\windows\containers")
        }
        None => stripped.ends_with(r"\microsoft\windows\containers"),
    }
}

/// Converts a signed Windows FILETIME (100ns ticks since 1601-01-01) to Unix
/// seconds. Returns `None` for zero or pre-1970 timestamps.
#[cfg(any(target_os = "windows", test))]
pub fn filetime_to_unix_secs(filetime: i64) -> Option<i64> {
    if filetime <= WINDOWS_TO_UNIX_EPOCH_TICKS {
        return None;
    }
    Some((filetime - WINDOWS_TO_UNIX_EPOCH_TICKS) / 10_000_000)
}

/// Classifies raw Windows file attributes and reparse point tag into
/// `(is_dir, is_symlink, is_hidden)`.
#[cfg(any(target_os = "windows", test))]
pub fn classify_windows_attrs(attrs: u32, reparse_tag: u32, name: &str) -> (bool, bool, bool) {
    let is_dir = (attrs & FILE_ATTR_DIRECTORY) != 0;
    let is_reparse = (attrs & FILE_ATTR_REPARSE_POINT) != 0;
    let is_cloud = is_reparse && is_cloud_placeholder_reparse_tag(reparse_tag);
    let is_symlink = is_reparse && !is_cloud;
    let is_hidden = (attrs & FILE_ATTR_HIDDEN) != 0 || name.starts_with('.');
    (is_dir, is_symlink, is_hidden)
}

/// Converts a Windows path into a NUL-terminated UTF-16 extended-length path
/// (`\\?\...` or `\\?\UNC\...`) suitable for Win32 file APIs.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn windows_long_path_wide(path: &Path) -> Vec<u16> {
    let raw = path.to_string_lossy();
    let normalized = raw.replace('/', "\\");
    let prefixed = if normalized.starts_with(r"\\?\") || normalized.starts_with(r"\\.\") {
        normalized
    } else if let Some(unc) = normalized.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{unc}")
    } else {
        format!(r"\\?\{normalized}")
    };
    prefixed.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Extracts the ASCII drive letter (e.g. `'C'`) from a local Windows path.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn windows_drive_letter(path: &Path) -> Option<char> {
    let raw = path.to_string_lossy();
    let stripped = raw.strip_prefix(r"\\?\").unwrap_or(raw.as_ref());
    let bytes = stripped.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some((bytes[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

/// Lists direct children of `dir` using the fastest available platform API.
///
/// Returns `None` when `dir` cannot be opened or enumerated.
pub fn list_dir_fast(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::list_dir_fast(dir)
    }
    #[cfg(not(target_os = "windows"))]
    {
        unix_impl::list_dir_fast(dir)
    }
}

/// Returns the filesystem directory ID (NTFS 64-bit File Reference Number) of
/// `dir`, when supported by the volume.
pub fn directory_file_id(dir: &Path) -> Option<u64> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::directory_file_id(dir)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = dir;
        None
    }
}

/// Returns `Some(true)` when the volume backing `path` reports a seek penalty
/// (mechanical hard drive), `Some(false)` for SSD/flash, or `None` if unknown.
pub fn incurs_seek_penalty(path: &Path) -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::incurs_seek_penalty(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        None
    }
}

#[cfg(not(target_os = "windows"))]
mod unix_impl {
    use super::PlatformDirEntry;
    use std::path::Path;

    pub(super) fn list_dir_fast(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
        #[cfg(target_os = "macos")]
        if let Some(entries) = macos_bulk::list_dir(dir) {
            return Some(entries);
        }
        list_dir_read_dir(dir)
    }

    fn list_dir_read_dir(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
        let read_dir = std::fs::read_dir(dir).ok()?;
        let mut entries = Vec::new();
        for child in read_dir.flatten() {
            let name = child.file_name().to_string_lossy().into_owned();
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(child.path()) else {
                continue;
            };
            let is_symlink = meta.file_type().is_symlink();
            let is_dir = meta.file_type().is_dir();
            let is_hidden = name.starts_with('.');
            let size = if is_dir || is_symlink {
                None
            } else {
                Some(meta.len())
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|timestamp| timestamp.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs() as i64);
            entries.push(PlatformDirEntry {
                name,
                is_dir,
                is_symlink,
                is_hidden,
                size,
                modified,
                file_id: None,
            });
        }
        Some(entries)
    }

    /// Batched macOS enumeration via `getattrlistbulk(2)`. The call fills one
    /// buffer with name, object type, modification time and file size for many
    /// entries at once, avoiding a per-entry `lstat`. Any failure returns
    /// `None` so the caller falls back to `read_dir`.
    #[cfg(target_os = "macos")]
    mod macos_bulk {
        use super::PlatformDirEntry;
        use std::cell::RefCell;
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        use std::path::Path;

        const ATTR_CMN_NAME: u32 = libc::ATTR_CMN_NAME;
        const ATTR_CMN_OBJTYPE: u32 = libc::ATTR_CMN_OBJTYPE;
        const ATTR_CMN_MODTIME: u32 = libc::ATTR_CMN_MODTIME;
        const ATTR_CMN_RETURNED_ATTRS: u32 = libc::ATTR_CMN_RETURNED_ATTRS;
        const ATTR_CMN_ERROR: u32 = 0x2000_0000;
        const ATTR_FILE_DATALENGTH: u32 = libc::ATTR_FILE_DATALENGTH;
        const VDIR: u32 = 2;
        const VLNK: u32 = 5;
        const BUFFER_BYTES: usize = 64 * 1024;

        thread_local! {
            static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        }

        struct Fd(libc::c_int);

        impl Drop for Fd {
            fn drop(&mut self) {
                // SAFETY: the descriptor was returned by `open` above and is
                // closed exactly once by this guard.
                unsafe {
                    libc::close(self.0);
                }
            }
        }

        fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
            bytes
                .get(at..at + 4)
                .map(|value| u32::from_ne_bytes(value.try_into().unwrap()))
        }

        fn read_i32(bytes: &[u8], at: usize) -> Option<i32> {
            bytes
                .get(at..at + 4)
                .map(|value| i32::from_ne_bytes(value.try_into().unwrap()))
        }

        fn read_i64(bytes: &[u8], at: usize) -> Option<i64> {
            bytes
                .get(at..at + 8)
                .map(|value| i64::from_ne_bytes(value.try_into().unwrap()))
        }

        fn read_u64(bytes: &[u8], at: usize) -> Option<u64> {
            bytes
                .get(at..at + 8)
                .map(|value| u64::from_ne_bytes(value.try_into().unwrap()))
        }

        fn parse_record(record: &[u8], out: &mut Vec<PlatformDirEntry>) -> Option<()> {
            if record.len() < 24 {
                return None;
            }
            let returned_common = read_u32(record, 4)?;
            let returned_file = read_u32(record, 16)?;
            let mut cursor = 24usize;
            if returned_common & ATTR_CMN_ERROR != 0 {
                let error = read_u32(record, cursor)?;
                cursor += 4;
                if error != 0 {
                    return Some(());
                }
            }
            let name_ref_at = cursor;
            let mut name = None;
            if returned_common & ATTR_CMN_NAME != 0 {
                let data_offset = read_i32(record, cursor)? as isize;
                let name_length = read_u32(record, cursor + 4)? as usize;
                cursor += 8;
                if name_length > 0 {
                    let start = name_ref_at as isize + data_offset;
                    let end = start.checked_add(name_length as isize)?;
                    if start < 0 || end as usize > record.len() {
                        return None;
                    }
                    let bytes = &record[start as usize..end as usize];
                    let bytes = bytes.strip_suffix(&[0]).unwrap_or(bytes);
                    if !bytes.contains(&0) {
                        let candidate = String::from_utf8_lossy(bytes).into_owned();
                        if !candidate.is_empty() && candidate != "." && candidate != ".." {
                            name = Some(candidate);
                        }
                    }
                }
            }
            parse_remaining(record, returned_common, returned_file, cursor, name, out)
        }

        fn parse_remaining(
            record: &[u8],
            returned_common: u32,
            returned_file: u32,
            mut cursor: usize,
            name: Option<String>,
            out: &mut Vec<PlatformDirEntry>,
        ) -> Option<()> {
            let mut obj_type = 0u32;
            if returned_common & ATTR_CMN_OBJTYPE != 0 {
                obj_type = read_u32(record, cursor)?;
                cursor += 4;
            }
            let mut modified = None;
            if returned_common & ATTR_CMN_MODTIME != 0 {
                let seconds = read_i64(record, cursor)?;
                if seconds >= 0 {
                    modified = Some(seconds);
                }
                cursor += 16;
            }
            let mut raw_size = None;
            if returned_file & ATTR_FILE_DATALENGTH != 0 {
                raw_size = read_u64(record, cursor);
            }
            let is_dir = obj_type == VDIR;
            let is_symlink = obj_type == VLNK;
            let size = if is_dir || is_symlink { None } else { raw_size };
            let Some(name) = name else {
                return Some(());
            };
            out.push(PlatformDirEntry {
                is_hidden: name.starts_with('.'),
                name,
                is_dir,
                is_symlink,
                size,
                modified,
                file_id: None,
            });
            Some(())
        }

        pub(super) fn list_dir(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
            let c_path = CString::new(dir.as_os_str().as_bytes()).ok()?;
            // SAFETY: `c_path` is NUL-terminated and valid for the call.
            let fd = unsafe {
                libc::open(
                    c_path.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
                )
            };
            if fd < 0 {
                return None;
            }
            let fd = Fd(fd);
            let mut attr_list = libc::attrlist {
                bitmapcount: libc::ATTR_BIT_MAP_COUNT,
                reserved: 0,
                commonattr: ATTR_CMN_RETURNED_ATTRS
                    | ATTR_CMN_NAME
                    | ATTR_CMN_OBJTYPE
                    | ATTR_CMN_MODTIME
                    | ATTR_CMN_ERROR,
                volattr: 0,
                dirattr: 0,
                fileattr: ATTR_FILE_DATALENGTH,
                forkattr: 0,
            };
            BUFFER.with(|cell| {
                let mut buffer = cell.borrow_mut();
                if buffer.len() < BUFFER_BYTES {
                    buffer.resize(BUFFER_BYTES, 0);
                }
                let mut entries = Vec::new();
                loop {
                    // SAFETY: `fd` is an open directory; `buffer` is writable
                    // for its full length during the call.
                    let count = unsafe {
                        libc::getattrlistbulk(
                            fd.0,
                            (&mut attr_list as *mut libc::attrlist).cast(),
                            buffer.as_mut_ptr().cast(),
                            buffer.len(),
                            0,
                        )
                    };
                    if count < 0 {
                        return None;
                    }
                    if count == 0 {
                        break;
                    }
                    let mut offset = 0usize;
                    for _ in 0..count {
                        let length = read_u32(&buffer, offset)? as usize;
                        let end = offset.checked_add(length)?;
                        if length < 24 || end > buffer.len() {
                            return None;
                        }
                        parse_record(&buffer[offset..end], &mut entries)?;
                        offset = end;
                    }
                }
                Some(entries)
            })
        }
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::cell::RefCell;
    use std::mem::size_of;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, GENERIC_READ, HANDLE,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FileIdExtdDirectoryInfo, FileIdExtdDirectoryRestartInfo, FileIdInfo,
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        GetFileInformationByHandleEx, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_EXTD_DIR_INFO,
        FILE_ID_INFO, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        FIND_FIRST_EX_LARGE_FETCH, OPEN_EXISTING, WIN32_FIND_DATAW,
    };
    use windows::Win32::System::Ioctl::{
        PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR,
        IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    use super::{
        classify_windows_attrs, filetime_to_unix_secs, is_windows_sandbox_containers,
        windows_drive_letter, windows_long_path_wide, PlatformDirEntry,
    };

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            // SAFETY: Closes a valid Win32 handle opened by `CreateFileW`.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    pub(super) fn list_dir_fast(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
        let program_data = std::env::var("ProgramData").ok();
        if is_windows_sandbox_containers(dir, program_data.as_deref()) {
            return Some(Vec::new());
        }
        list_with_file_ids(dir).or_else(|| list_with_find_first_ex(dir))
    }

    fn list_with_file_ids(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
        let wide = windows_long_path_wide(dir);
        // SAFETY: Opens the directory read-only for enumeration; closed via `HandleGuard`.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_READ.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .ok()
        .map(HandleGuard)?;

        thread_local! {
            static BATCH_BUF: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
        }

        BATCH_BUF.with(|cell| {
            let mut buffer = cell.borrow_mut();
            if buffer.len() < 8 * 1024 {
                buffer.resize(8 * 1024, 0);
            }
            let byte_capacity = (buffer.len() * size_of::<u64>()) as u32;
            let mut entries = Vec::new();
            let mut first = true;
            loop {
                let info_class = if first {
                    FileIdExtdDirectoryRestartInfo
                } else {
                    FileIdExtdDirectoryInfo
                };
                // SAFETY: `buffer` is 8-byte aligned (`Vec<u64>`) and sized to
                // `byte_capacity` bytes for `FILE_ID_EXTD_DIR_INFO` batches.
                let ok = unsafe {
                    GetFileInformationByHandleEx(
                        handle.0,
                        info_class,
                        buffer.as_mut_ptr() as *mut _,
                        byte_capacity,
                    )
                };
                if ok.is_err() {
                    if first {
                        return None;
                    }
                    break;
                }
                first = false;
                let base = buffer.as_ptr() as *const u8;
                let mut offset = 0usize;
                loop {
                    if offset + size_of::<FILE_ID_EXTD_DIR_INFO>() > byte_capacity as usize {
                        break;
                    }
                    // SAFETY: `offset` stays within `buffer` and Windows aligns
                    // each `FILE_ID_EXTD_DIR_INFO` record on an 8-byte boundary.
                    let info = unsafe { &*(base.add(offset) as *const FILE_ID_EXTD_DIR_INFO) };
                    let name_units_len = (info.FileNameLength as usize) / 2;
                    let name_offset =
                        offset + size_of::<FILE_ID_EXTD_DIR_INFO>() - size_of::<u16>();
                    if name_offset + name_units_len * 2 > byte_capacity as usize {
                        break;
                    }
                    // SAFETY: Verified `FileName` lies inside `buffer`.
                    let name_units = unsafe {
                        std::slice::from_raw_parts(info.FileName.as_ptr(), name_units_len)
                    };
                    if name_units != [b'.' as u16] && name_units != [b'.' as u16, b'.' as u16] {
                        let name = String::from_utf16_lossy(name_units);
                        if !name.is_empty() {
                            let (is_dir, is_symlink, is_hidden) = classify_windows_attrs(
                                info.FileAttributes,
                                info.ReparsePointTag,
                                &name,
                            );
                            let size = if is_dir || is_symlink || info.EndOfFile < 0 {
                                None
                            } else {
                                Some(info.EndOfFile as u64)
                            };
                            let modified = filetime_to_unix_secs(info.LastWriteTime);
                            let raw_id = u64::from_le_bytes(
                                info.FileId.Identifier[0..8].try_into().unwrap_or([0u8; 8]),
                            );
                            let file_id = (is_dir && !is_symlink && raw_id != 0).then_some(raw_id);
                            entries.push(PlatformDirEntry {
                                name,
                                is_dir,
                                is_symlink,
                                is_hidden,
                                size,
                                modified,
                                file_id,
                            });
                        }
                    }
                    if info.NextEntryOffset == 0 {
                        break;
                    }
                    offset += info.NextEntryOffset as usize;
                }
            }
            Some(entries)
        })
    }

    fn list_with_find_first_ex(dir: &Path) -> Option<Vec<PlatformDirEntry>> {
        let mut pattern = windows_long_path_wide(dir);
        pattern.pop();
        if pattern.last() != Some(&(b'\\' as u16)) {
            pattern.push(b'\\' as u16);
        }
        pattern.push(b'*' as u16);
        pattern.push(0);

        let mut find_data = WIN32_FIND_DATAW::default();
        // SAFETY: `pattern` is NUL-terminated UTF-16 and `find_data` is valid
        // writable memory for `FindFirstFileExW`.
        let handle = match unsafe {
            FindFirstFileExW(
                PCWSTR(pattern.as_ptr()),
                FindExInfoBasic,
                &mut find_data as *mut _ as *mut _,
                FindExSearchNameMatch,
                None,
                FIND_FIRST_EX_LARGE_FETCH,
            )
        } {
            Ok(handle) => handle,
            Err(_) => {
                let code = unsafe { GetLastError() };
                return if code == ERROR_FILE_NOT_FOUND {
                    Some(Vec::new())
                } else {
                    None
                };
            }
        };

        let mut entries = Vec::new();
        loop {
            let end = find_data
                .cFileName
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(find_data.cFileName.len());
            let name_units = &find_data.cFileName[..end];
            if name_units != [b'.' as u16] && name_units != [b'.' as u16, b'.' as u16] {
                let name = String::from_utf16_lossy(name_units);
                if !name.is_empty() {
                    let (is_dir, is_symlink, is_hidden) = classify_windows_attrs(
                        find_data.dwFileAttributes,
                        find_data.dwReserved0,
                        &name,
                    );
                    let size = if is_dir || is_symlink {
                        None
                    } else {
                        let combined = ((find_data.nFileSizeHigh as u64) << 32)
                            | (find_data.nFileSizeLow as u64);
                        Some(combined)
                    };
                    let filetime = ((find_data.ftLastWriteTime.dwHighDateTime as i64) << 32)
                        | (find_data.ftLastWriteTime.dwLowDateTime as i64);
                    let modified = filetime_to_unix_secs(filetime);
                    entries.push(PlatformDirEntry {
                        name,
                        is_dir,
                        is_symlink,
                        is_hidden,
                        size,
                        modified,
                        file_id: None,
                    });
                }
            }
            // SAFETY: `handle` is open and `find_data` is writable.
            if unsafe { FindNextFileW(handle, &mut find_data) }.is_err() {
                let code = unsafe { GetLastError() };
                let _ = unsafe { FindClose(handle) };
                return if code == ERROR_NO_MORE_FILES {
                    Some(entries)
                } else {
                    None
                };
            }
        }
    }

    pub(super) fn directory_file_id(dir: &Path) -> Option<u64> {
        let wide = windows_long_path_wide(dir);
        // SAFETY: Opens directory attributes-only; closed via `HandleGuard`.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
        }
        .ok()
        .map(HandleGuard)?;
        let mut info = FILE_ID_INFO::default();
        // SAFETY: `info` matches `FileIdInfo`'s expected struct and size.
        unsafe {
            GetFileInformationByHandleEx(
                handle.0,
                FileIdInfo,
                &mut info as *mut _ as *mut _,
                size_of::<FILE_ID_INFO>() as u32,
            )
        }
        .ok()?;
        let frn = u64::from_le_bytes(info.FileId.Identifier[0..8].try_into().ok()?);
        (frn != 0).then_some(frn)
    }

    pub(super) fn incurs_seek_penalty(path: &Path) -> Option<bool> {
        let letter = windows_drive_letter(path)?;
        let volume: Vec<u16> = format!(r"\\.\{letter}:")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: Zero-access volume handle for storage property query only.
        let handle = unsafe {
            CreateFileW(
                PCWSTR(volume.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
        }
        .ok()
        .map(HandleGuard)?;
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceSeekPenaltyProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut desc = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
        let mut returned = 0u32;
        // SAFETY: Input/output structs match `IOCTL_STORAGE_QUERY_PROPERTY`.
        unsafe {
            DeviceIoControl(
                handle.0,
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&query as *const _ as *const _),
                size_of::<STORAGE_PROPERTY_QUERY>() as u32,
                Some(&mut desc as *mut _ as *mut _),
                size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
                Some(&mut returned),
                None,
            )
        }
        .ok()?;
        Some(desc.IncursSeekPenalty != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_placeholder_tag_matches_cloud_family_only() {
        assert!(is_cloud_placeholder_reparse_tag(0x9000_001A));
        assert!(is_cloud_placeholder_reparse_tag(0x9000_301A));
        assert!(is_cloud_placeholder_reparse_tag(0x9000_F01A));
        // Windows Sandbox container base image tag must NOT be treated as Cloud Files.
        assert!(!is_cloud_placeholder_reparse_tag(0x9000_1018));
        // Symlink and mount point / junction tags.
        assert!(!is_cloud_placeholder_reparse_tag(0xA000_000C));
        assert!(!is_cloud_placeholder_reparse_tag(0xA000_0003));
    }

    #[test]
    fn windows_attrs_allow_cloud_dirs_but_mark_junctions_as_symlinks() {
        let cloud_dir = classify_windows_attrs(
            FILE_ATTR_DIRECTORY | FILE_ATTR_REPARSE_POINT,
            0x9000_101A,
            "OneDrive",
        );
        assert_eq!(cloud_dir, (true, false, false));

        let junction = classify_windows_attrs(
            FILE_ATTR_DIRECTORY | FILE_ATTR_REPARSE_POINT,
            0xA000_0003,
            "LinkDir",
        );
        assert_eq!(junction, (true, true, false));

        let hidden_file = classify_windows_attrs(FILE_ATTR_HIDDEN, 0, "desktop.ini");
        assert_eq!(hidden_file, (false, false, true));
    }

    #[test]
    fn detects_windows_sandbox_containers_path() {
        assert!(is_windows_sandbox_containers(
            Path::new(r"\\?\C:\ProgramData\Microsoft\Windows\Containers"),
            Some(r"C:\ProgramData"),
        ));
        assert!(is_windows_sandbox_containers(
            Path::new(r"D:\Data\Microsoft\Windows\Containers\"),
            Some(r"D:\Data"),
        ));
        assert!(!is_windows_sandbox_containers(
            Path::new(r"C:\Users\me\Containers"),
            Some(r"C:\ProgramData"),
        ));
    }

    #[test]
    fn converts_windows_filetime_and_long_paths() {
        assert_eq!(filetime_to_unix_secs(0), None);
        assert_eq!(filetime_to_unix_secs(116_444_736_000_000_000), None);
        assert_eq!(filetime_to_unix_secs(116_444_736_100_000_000), Some(10));

        let local = String::from_utf16_lossy(&windows_long_path_wide(Path::new(r"C:\Docs")));
        assert_eq!(local, "\\\\?\\C:\\Docs\0");
        let unc = String::from_utf16_lossy(&windows_long_path_wide(Path::new(r"\\nas\share")));
        assert_eq!(unc, "\\\\?\\UNC\\nas\\share\0");
        assert_eq!(
            windows_drive_letter(Path::new(r"\\?\d:\Projects")),
            Some('D')
        );
        assert_eq!(windows_drive_letter(Path::new(r"\\nas\share")), None);
    }

    #[test]
    fn list_dir_fast_reads_temp_directory() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("hello.txt"), b"abc").unwrap();
        std::fs::create_dir(temp.path().join("sub")).unwrap();
        let entries = list_dir_fast(temp.path()).unwrap();
        assert!(entries
            .iter()
            .any(|entry| entry.name == "hello.txt" && !entry.is_dir && entry.size == Some(3)));
        assert!(entries
            .iter()
            .any(|entry| entry.name == "sub" && entry.is_dir));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_bulk_listing_reads_files_dirs_links_hidden_and_unicode_entries() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("hello.txt"), b"abc").unwrap();
        std::fs::create_dir(temp.path().join("sub")).unwrap();
        symlink("hello.txt", temp.path().join("link")).unwrap();
        std::fs::write(temp.path().join(".hidden"), b"x").unwrap();
        std::fs::write(temp.path().join("文档.md"), b"unicode").unwrap();

        let entries = list_dir_fast(temp.path()).unwrap();
        let find = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("{name} should be listed"))
        };
        let hello = find("hello.txt");
        assert!(!hello.is_dir && !hello.is_symlink);
        assert_eq!(hello.size, Some(3));
        assert!(hello.modified.is_some());
        let sub = find("sub");
        assert!(sub.is_dir && !sub.is_symlink && sub.size.is_none());
        let link = find("link");
        assert!(link.is_symlink && !link.is_dir && link.size.is_none());
        assert!(find(".hidden").is_hidden);
        assert_eq!(find("文档.md").size, Some(7));
        assert_eq!(entries.len(), 5);
    }

    #[test]
    fn fast_listing_directory_frn_matches_directory_file_id() {
        let temp = tempfile::tempdir().unwrap();
        let sub = temp.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let Some(expected_frn) = directory_file_id(&sub) else {
            return;
        };
        let entries = list_dir_fast(temp.path()).unwrap();
        let listed = entries
            .iter()
            .find(|entry| entry.name == "sub")
            .expect("sub directory listed");
        assert!(listed.is_dir);
        assert_eq!(listed.file_id, Some(expected_frn));
    }
}
