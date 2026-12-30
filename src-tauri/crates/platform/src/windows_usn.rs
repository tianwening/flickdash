//! Unprivileged NTFS USN change journal reader for Windows 10 1709+.
//!
//! Uses `FSCTL_QUERY_USN_JOURNAL` and `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` on
//! a regular read-attributes handle (no administrator privileges required).
//! Unprivileged records omit filenames but retain `ParentFileReferenceNumber`,
//! which lets the indexer re-list only the folders that actually changed.

#[cfg(any(target_os = "windows", test))]
use std::collections::HashSet;
use std::path::Path;

/// Saved journal checkpoint for an NTFS volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsnCursor {
    pub journal_id: u64,
    pub next_usn: i64,
}

/// Current state of a volume's USN change journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsnJournalInfo {
    pub journal_id: u64,
    pub first_usn: i64,
    pub next_usn: i64,
}

/// Why a saved USN checkpoint cannot be caught up incrementally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsnGap {
    /// Journal was recreated, wrapped past `saved.next_usn`, or too many
    /// folders changed (caller should fall back to a full scan).
    Lost,
    /// Volume has no journal (FAT/exFAT/SMB/non-Windows) or ioctl failed.
    Unreadable,
}

/// Changed parent folder file reference numbers and the updated checkpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsnCatchUp {
    pub changed_parent_frns: Vec<u64>,
    pub next_cursor: UsnCursor,
}

/// Checks whether `saved` still lies within the journal's live `[first, next]`
/// range for the same `journal_id`.
#[cfg(any(target_os = "windows", test))]
pub fn validate_journal_window(saved: UsnCursor, current: UsnJournalInfo) -> Result<(), UsnGap> {
    if saved.journal_id != current.journal_id
        || saved.next_usn < current.first_usn
        || saved.next_usn > current.next_usn
    {
        return Err(UsnGap::Lost);
    }
    Ok(())
}

/// Parses one raw buffer returned by `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`
/// containing an 8-byte next USN followed by aligned `USN_RECORD_V2` entries.
///
/// Inserts each v2 record's `ParentFileReferenceNumber` into `folders` and
/// returns the buffer's next USN cursor, or `Err(UsnGap::Lost)` once
/// `folders.len()` exceeds `max_folders`.
#[cfg(any(target_os = "windows", test))]
pub fn parse_usn_v2_buffer(
    buffer: &[u8],
    max_folders: usize,
    folders: &mut HashSet<u64>,
) -> Result<Option<i64>, UsnGap> {
    const RECORD_V2_MIN_HEADER: usize = 60;
    if buffer.len() < 8 {
        return Ok(None);
    }
    let next_usn = i64::from_le_bytes(buffer[0..8].try_into().unwrap());
    let mut offset = 8usize;
    while offset + RECORD_V2_MIN_HEADER <= buffer.len() {
        let record_len =
            u32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap()) as usize;
        if record_len < RECORD_V2_MIN_HEADER || offset + record_len > buffer.len() {
            break;
        }
        let major_version = u16::from_le_bytes(buffer[offset + 4..offset + 6].try_into().unwrap());
        if major_version == 2 {
            let parent_frn =
                u64::from_le_bytes(buffer[offset + 16..offset + 24].try_into().unwrap());
            if parent_frn != 0 {
                folders.insert(parent_frn);
                if folders.len() > max_folders {
                    return Err(UsnGap::Lost);
                }
            }
        }
        offset += record_len;
    }
    Ok(Some(next_usn))
}

/// Queries the current USN journal state for the volume holding `path`.
pub fn query_journal(path: &Path) -> Option<UsnJournalInfo> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::query_journal(path)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        None
    }
}

/// Reads all parent folder FRNs modified since `saved` on the volume holding
/// `path`, without requiring administrator privileges.
pub fn changed_parent_frns(
    path: &Path,
    saved: UsnCursor,
    max_folders: usize,
) -> Result<UsnCatchUp, UsnGap> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::changed_parent_frns(path, saved, max_folders)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (path, saved, max_folders);
        Err(UsnGap::Unreadable)
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::collections::HashSet;
    use std::mem::size_of;
    use std::path::Path;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Ioctl::{
        FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, READ_USN_JOURNAL_DATA_V1,
        USN_JOURNAL_DATA_V0,
    };
    use windows::Win32::System::IO::DeviceIoControl;

    use crate::fs_scan::windows_long_path_wide;

    use super::{
        parse_usn_v2_buffer, validate_journal_window, UsnCatchUp, UsnCursor, UsnGap, UsnJournalInfo,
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

    fn open_volume_dir(path: &Path) -> Option<HandleGuard> {
        let wide = windows_long_path_wide(path);
        // SAFETY: Opens the folder with `FILE_READ_ATTRIBUTES` only (unprivileged).
        unsafe {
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
        .map(HandleGuard)
    }

    fn query_on_handle(handle: HANDLE) -> Option<UsnJournalInfo> {
        let mut data = USN_JOURNAL_DATA_V0::default();
        let mut returned = 0u32;
        // SAFETY: `data` matches `FSCTL_QUERY_USN_JOURNAL`'s output struct.
        unsafe {
            DeviceIoControl(
                handle,
                FSCTL_QUERY_USN_JOURNAL,
                None,
                0,
                Some(&mut data as *mut _ as *mut _),
                size_of::<USN_JOURNAL_DATA_V0>() as u32,
                Some(&mut returned),
                None,
            )
        }
        .ok()?;
        Some(UsnJournalInfo {
            journal_id: data.UsnJournalID,
            first_usn: data.FirstUsn,
            next_usn: data.NextUsn,
        })
    }

    pub(super) fn query_journal(path: &Path) -> Option<UsnJournalInfo> {
        let handle = open_volume_dir(path)?;
        query_on_handle(handle.0)
    }

    pub(super) fn changed_parent_frns(
        path: &Path,
        saved: UsnCursor,
        max_folders: usize,
    ) -> Result<UsnCatchUp, UsnGap> {
        let handle = open_volume_dir(path).ok_or(UsnGap::Unreadable)?;
        let current = query_on_handle(handle.0).ok_or(UsnGap::Unreadable)?;
        validate_journal_window(saved, current)?;

        if saved.next_usn == current.next_usn {
            return Ok(UsnCatchUp {
                changed_parent_frns: Vec::new(),
                next_cursor: saved,
            });
        }

        let mut request = READ_USN_JOURNAL_DATA_V1 {
            StartUsn: saved.next_usn,
            ReasonMask: u32::MAX,
            ReturnOnlyOnClose: 0,
            Timeout: 0,
            BytesToWaitFor: 0,
            UsnJournalID: saved.journal_id,
            MinMajorVersion: 2,
            MaxMajorVersion: 2,
        };
        let mut buffer = vec![0u8; 64 * 1024];
        let mut folders = HashSet::new();
        let mut cursor = saved.next_usn;

        while cursor < current.next_usn {
            let mut returned = 0u32;
            // SAFETY: Input struct and 64 KiB output buffer match
            // `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`.
            let status = unsafe {
                DeviceIoControl(
                    handle.0,
                    FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
                    Some(&request as *const _ as *const _),
                    size_of::<READ_USN_JOURNAL_DATA_V1>() as u32,
                    Some(buffer.as_mut_ptr() as *mut _),
                    buffer.len() as u32,
                    Some(&mut returned),
                    None,
                )
            };
            if status.is_err() {
                return Err(match query_on_handle(handle.0) {
                    Some(now) if now.journal_id == saved.journal_id && cursor >= now.first_usn => {
                        UsnGap::Unreadable
                    }
                    _ => UsnGap::Lost,
                });
            }
            let Some(next) =
                parse_usn_v2_buffer(&buffer[..returned as usize], max_folders, &mut folders)?
            else {
                break;
            };
            if next <= cursor {
                break;
            }
            cursor = next;
            request.StartUsn = next;
        }

        Ok(UsnCatchUp {
            changed_parent_frns: folders.into_iter().collect(),
            next_cursor: UsnCursor {
                journal_id: saved.journal_id,
                next_usn: cursor,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_usn_v2_record(major: u16, parent_frn: u64) -> Vec<u8> {
        let mut rec = vec![0u8; 64];
        rec[0..4].copy_from_slice(&(64u32).to_le_bytes());
        rec[4..6].copy_from_slice(&major.to_le_bytes());
        rec[16..24].copy_from_slice(&parent_frn.to_le_bytes());
        rec
    }

    #[test]
    fn validates_journal_window_boundaries() {
        let info = UsnJournalInfo {
            journal_id: 99,
            first_usn: 1000,
            next_usn: 5000,
        };
        assert_eq!(
            validate_journal_window(
                UsnCursor {
                    journal_id: 99,
                    next_usn: 1000,
                },
                info
            ),
            Ok(())
        );
        assert_eq!(
            validate_journal_window(
                UsnCursor {
                    journal_id: 99,
                    next_usn: 5000,
                },
                info
            ),
            Ok(())
        );
        assert_eq!(
            validate_journal_window(
                UsnCursor {
                    journal_id: 100,
                    next_usn: 2000,
                },
                info
            ),
            Err(UsnGap::Lost)
        );
        assert_eq!(
            validate_journal_window(
                UsnCursor {
                    journal_id: 99,
                    next_usn: 999,
                },
                info
            ),
            Err(UsnGap::Lost)
        );
        assert_eq!(
            validate_journal_window(
                UsnCursor {
                    journal_id: 99,
                    next_usn: 5001,
                },
                info
            ),
            Err(UsnGap::Lost)
        );
    }

    #[test]
    fn parses_usn_v2_buffer_and_enforces_folder_cap() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&(8192i64).to_le_bytes());
        buf.extend_from_slice(&build_usn_v2_record(2, 0x1001));
        buf.extend_from_slice(&build_usn_v2_record(3, 0x9999)); // non-v2 ignored
        buf.extend_from_slice(&build_usn_v2_record(2, 0x1002));
        buf.extend_from_slice(&build_usn_v2_record(2, 0x1001)); // duplicate deduped

        let mut folders = HashSet::new();
        let next = parse_usn_v2_buffer(&buf, 10, &mut folders).unwrap();
        assert_eq!(next, Some(8192));
        assert_eq!(folders.len(), 2);
        assert!(folders.contains(&0x1001));
        assert!(folders.contains(&0x1002));

        let mut capped = HashSet::new();
        assert_eq!(parse_usn_v2_buffer(&buf, 1, &mut capped), Err(UsnGap::Lost));
    }

    #[test]
    fn live_unprivileged_journal_reports_changed_parent_frn() {
        let temp = tempfile::tempdir().unwrap();
        let Some(current) = query_journal(temp.path()) else {
            return;
        };
        let Some(dir_frn) = crate::fs_scan::directory_file_id(temp.path()) else {
            return;
        };
        let saved = UsnCursor {
            journal_id: current.journal_id,
            next_usn: current.next_usn,
        };
        std::fs::write(temp.path().join("usn-probe.txt"), b"hello").unwrap();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            match changed_parent_frns(temp.path(), saved, 100_000) {
                Ok(catch_up) => {
                    if catch_up.changed_parent_frns.contains(&dir_frn) {
                        return;
                    }
                }
                Err(UsnGap::Unreadable) => continue,
                Err(UsnGap::Lost) => break,
            }
        }
        panic!("expected directory FRN {dir_frn} in changed_parent_frns");
    }
}
