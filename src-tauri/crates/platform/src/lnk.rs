//! Pure ShellLink (`.lnk`) parsing.
//!
//! Windows shortcuts are read on every scan and again whenever an icon is
//! requested, and the shell's COM interfaces only exist in a Windows build.
//! The binary format is documented in full, so the parsing lives here as a
//! pure function over bytes: it compiles and is covered by unit tests on
//! macOS. The directory walk and the small amount of file reading sit here
//! too, with the environment injected, so the whole scan can be tested against
//! synthetic shortcut files. Only the icon call stays in `windows.rs`.
//!
//! Truncated and malformed input is expected, not exceptional. Parsing never
//! panics: a section that cannot be read is skipped so the remaining fields
//! still describe the shortcut as well as the bytes allow.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::paths::{
    clean_display_name, depth_allowed, is_shortcut_file_name, normalize_windows_path,
    normalized_key, shortcut_display_name, NormalizedPath,
};

/// Cap on the bytes read from a shortcut file. Real shortcuts are a few
/// hundred bytes, and the scan reads many of them, so there is no reason to
/// buffer more than this.
pub const MAX_LNK_BYTES: u64 = 1 << 20;

const HEADER_SIZE: usize = 76;

/// `{00021401-0000-0000-C000-000000000046}` in on-disk byte order.
const LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

const HAS_LINK_TARGET_ID_LIST: u32 = 0x0000_0001;
const HAS_LINK_INFO: u32 = 0x0000_0002;
const HAS_NAME: u32 = 0x0000_0004;
const HAS_RELATIVE_PATH: u32 = 0x0000_0008;
const HAS_WORKING_DIR: u32 = 0x0000_0010;
const HAS_ARGUMENTS: u32 = 0x0000_0020;
const HAS_ICON_LOCATION: u32 = 0x0000_0040;
const IS_UNICODE: u32 = 0x0000_0080;
const FORCE_NO_LINK_INFO: u32 = 0x0000_0100;

const VOLUME_ID_AND_LOCAL_BASE_PATH: u32 = 0x0000_0001;
const COMMON_NETWORK_RELATIVE_LINK: u32 = 0x0000_0002;

const LINK_INFO_MIN_SIZE: u32 = 28;
const LINK_INFO_UNICODE_HEADER_SIZE: u32 = 0x24;
const COMMON_NETWORK_RELATIVE_LINK_MIN_SIZE: u32 = 20;
const COMMON_NETWORK_RELATIVE_LINK_UNICODE_NET_NAME_OFFSET: u32 = 0x14;
const ENVIRONMENT_VARIABLE_DATA_BLOCK: u32 = 0xA000_0001;
const ENVIRONMENT_ANSI_WIDTH: usize = 260;
const MINIMUM_EXTRA_DATA_BLOCK: u32 = 4;

/// Environment lookup injected by the caller, so `%VARIABLE%` expansion stays
/// testable without touching real process state.
pub type Environment<'a> = &'a (dyn Fn(&str) -> Option<String> + 'a);

/// What a shortcut file says about itself.
///
/// Every field is optional because shortcuts routinely omit parts of the
/// format: one pointing at a network share has no local base path, one written
/// by an installer may only carry a relative path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutInfo {
    /// Best absolute target readable without knowing where the shortcut lives:
    /// the local base path, or the share plus its path suffix.
    pub target: Option<String>,
    /// `NAME_STRING`, the display name the shortcut's author chose. Explorer
    /// does not show it, but it is worth searching on.
    pub label: Option<String>,
    /// `RELATIVE_PATH`, resolved against the directory holding the shortcut.
    pub relative_path: Option<String>,
    /// `WORKING_DIR`.
    pub working_dir: Option<String>,
    /// `COMMAND_LINE_ARGUMENTS`.
    pub arguments: Option<String>,
    /// `ICON_LOCATION`, possibly with `%VARIABLE%` references and an optional
    /// `,index` suffix that only some writers add.
    pub icon_location: Option<String>,
    /// Target from the environment variable data block, before expansion.
    pub environment_target: Option<String>,
    /// `IconIndex` from the header. It belongs to `icon_location`.
    pub icon_index: i32,
    /// Set when `ForceNoLinkInfo` is present: the link info then describes a
    /// path that may not exist any more (removable media), so the environment
    /// block and the relative path are trusted ahead of it.
    pub link_info_untrusted: bool,
    /// `\\server\share` from the common network relative link.
    pub net_name: Option<String>,
    /// Drive letter the share was mapped to, for example `Z:`.
    pub device_name: Option<String>,
    /// Local base path, in the widest character form the file provided.
    pub local_base_path: Option<String>,
    /// Path suffix appended to the local base path or to the share.
    pub common_path_suffix: Option<String>,
}

/// One directory entry as the scan sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanEntry {
    pub path: PathBuf,
    pub is_dir: bool,
}

/// The file system the shortcut scan runs against.
///
/// Injecting it keeps the walk testable on macOS with synthetic directories,
/// and keeps the environment used for `%VARIABLE%` expansion under the test's
/// control instead of reading the real process environment.
pub trait ShortcutFileSystem {
    /// Directories and files directly inside `directory`. An empty result also
    /// covers unreadable directories: the scan has no way to do better and no
    /// reason to fail.
    fn read_directory(&self, directory: &Path) -> Vec<ScanEntry>;

    /// Raw bytes of a shortcut file, or `None` when it cannot be read.
    fn read_shortcut(&self, path: &Path) -> Option<Vec<u8>>;

    /// Value of an environment variable used inside a shortcut.
    fn environment(&self, key: &str) -> Option<String>;
}

/// One shortcut found by the scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedShortcut {
    /// Path of the `.lnk` file. Launching that keeps the shortcut's own
    /// working directory, arguments and elevation requirement.
    pub path: PathBuf,
    pub title: String,
    pub keywords: Vec<String>,
    /// Resolved absolute target, when the shortcut stated one.
    pub target: Option<String>,
}

/// Walks the Start Menu scopes and turns every shortcut into an entry.
///
/// Duplicates are dropped by normalized path, so the same shortcut reached
/// through both the machine and the user scope is listed once. A shortcut that
/// cannot be parsed still appears, titled by its file name: a launcher that
/// hides installed applications over a damaged `.lnk` is worse than one that
/// shows a plain name.
pub fn scan_shortcuts(
    file_system: &dyn ShortcutFileSystem,
    scopes: &[PathBuf],
) -> Vec<ScannedShortcut> {
    let mut found: Vec<ScannedShortcut> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for scope in scopes {
        collect_directory(file_system, scope, 0, &mut found, &mut seen);
    }
    found
}

fn collect_directory(
    file_system: &dyn ShortcutFileSystem,
    directory: &Path,
    depth: usize,
    found: &mut Vec<ScannedShortcut>,
    seen: &mut HashSet<String>,
) {
    if !depth_allowed(depth) {
        return;
    }
    for entry in file_system.read_directory(directory) {
        if entry.is_dir {
            collect_directory(file_system, &entry.path, depth + 1, found, seen);
            continue;
        }
        let name = entry
            .path
            .file_name()
            .map(|value| value.to_string_lossy().to_string());
        let Some(name) = name.filter(|name| is_shortcut_file_name(name)) else {
            continue;
        };
        if !seen.insert(normalized_key(&entry.path.to_string_lossy())) {
            continue;
        }
        let parsed = file_system
            .read_shortcut(&entry.path)
            .and_then(|bytes| parse_shortcut(&bytes))
            .unwrap_or_default();
        let Some(entry) = describe_shortcut(Some(name.as_str()), &parsed, &entry.path, &|key| {
            file_system.environment(key)
        }) else {
            continue;
        };
        found.push(entry);
    }
}

/// Titles a shortcut and collects its search keywords.
pub fn describe_shortcut(
    name: Option<&str>,
    info: &ShortcutInfo,
    path: &Path,
    env: Environment<'_>,
) -> Option<ScannedShortcut> {
    let directory = parent_directory(&path.to_string_lossy());
    let target = info.resolve_target(directory.as_deref(), env);
    let title = display_title(name, info)?;
    let mut keywords = search_keywords(info, name);
    // The executable's own name lets a user reach the entry by typing what the
    // installed program is called, which a localized shortcut title hides. The
    // resolved target counts too, because that is the only place an
    // environment-block shortcut records the program at all. A full path is
    // deliberately not a keyword: it adds noise, and its separators are
    // characters a display name may not contain.
    for extra in [
        target.as_deref().and_then(file_name).as_deref(),
        info.target_name().as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let Some(cleaned) = clean_display_name(extra) else {
            continue;
        };
        if cleaned != title && !keywords.iter().any(|existing| existing == &cleaned) {
            keywords.push(cleaned);
        }
    }
    Some(ScannedShortcut {
        path: path.to_path_buf(),
        title,
        keywords,
        target,
    })
}

/// Reads a shortcut file, refusing anything that could not be a shortcut.
pub fn read_shortcut_bytes<R: Read>(
    path: &Path,
    open: impl FnOnce(&Path) -> std::io::Result<R>,
) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.is_dir() || metadata.len() == 0 || metadata.len() > MAX_LNK_BYTES {
        return None;
    }
    let mut file = open(path).ok()?;
    let mut bytes = Vec::with_capacity((metadata.len() as usize).min(4096));
    // The declared limit was checked against the metadata, but a file can grow
    // between the two reads, so the read itself is bounded too.
    let limit = MAX_LNK_BYTES + 1;
    let read = file.by_ref().take(limit).read_to_end(&mut bytes).ok()?;
    if read == 0 || read as u64 > MAX_LNK_BYTES {
        return None;
    }
    Some(bytes)
}

/// Reads shortcuts and directories from the real file system.
///
/// This is the implementation `windows.rs` uses. It is not Windows specific —
/// it only touches `std::fs` and the process environment — so the scan can be
/// exercised on macOS against temporary directories holding synthetic
/// shortcut files.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalFileSystem;

impl ShortcutFileSystem for LocalFileSystem {
    fn read_directory(&self, directory: &Path) -> Vec<ScanEntry> {
        let Ok(children) = std::fs::read_dir(directory) else {
            return Vec::new();
        };
        children
            .flatten()
            .map(|child| {
                let path = child.path();
                // `file_type` comes from the directory entry, so no extra stat
                // per child, and symlinks are reported as what they point to.
                let is_dir = child
                    .file_type()
                    .map(|kind| kind.is_dir())
                    .unwrap_or_else(|_| path.is_dir());
                ScanEntry { path, is_dir }
            })
            .collect()
    }

    fn read_shortcut(&self, path: &Path) -> Option<Vec<u8>> {
        read_shortcut_bytes(path, |target: &Path| std::fs::File::open(target))
    }

    fn environment(&self, key: &str) -> Option<String> {
        std::env::var_os(key).map(|value| value.to_string_lossy().to_string())
    }
}

/// Where an icon should be read from, and which entry inside that file.
/// Where an icon should be read from, and which entry inside that file.
/// Where an icon should be read from, and which entry inside that file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconSource {
    pub path: String,
    pub index: i32,
}

impl ShortcutInfo {
    /// File name of the resolved target, without its directory. Useful as a
    /// search keyword, because a localized shortcut title hides the executable
    /// name users actually type.
    pub fn target_name(&self) -> Option<String> {
        self.target.as_deref().and_then(file_name)
    }

    /// Resolves the target the shortcut points at.
    ///
    /// `shortcut_dir` is the directory holding the `.lnk` file and `env`
    /// resolves `%VARIABLE%` references. Returns `None` when no absolute
    /// target can be derived, which the caller answers by keeping the
    /// shortcut's own path.
    pub fn resolve_target(
        &self,
        shortcut_dir: Option<&str>,
        env: Environment<'_>,
    ) -> Option<String> {
        let link_info = absolute_from_link_info(self);
        let environment = self
            .environment_target
            .as_deref()
            .map(|raw| expand_environment(raw, env))
            .filter(|value| is_absolute_path(value));
        // `ForceNoLinkInfo` says the recorded link info may point at media
        // that is no longer attached, so the environment block wins there and
        // the link info is only a fallback.
        let (first, second) = if self.link_info_untrusted {
            (environment, link_info.clone())
        } else {
            (link_info.clone(), environment)
        };
        let relative = self
            .relative_path
            .as_deref()
            .and_then(|relative| shortcut_dir.and_then(|dir| join_windows_path(dir, relative)));
        // A relative link info path still names the target once it is read
        // against the shortcut's own directory.
        let relative_link_info = link_info.and_then(|path| {
            if is_absolute_path(&path) {
                return None;
            }
            shortcut_dir.and_then(|dir| join_windows_path(dir, &path))
        });
        [first, second, relative, relative_link_info]
            .into_iter()
            .flatten()
            .find(|candidate| is_absolute_path(candidate))
    }

    /// Chooses the file to read the icon from.
    ///
    /// A shortcut may name its own icon file, which wins over the target's
    /// embedded icon; the header's `IconIndex` only applies to that explicit
    /// location.
    pub fn icon_source(
        &self,
        shortcut_dir: Option<&str>,
        target: Option<&str>,
        env: Environment<'_>,
    ) -> Option<IconSource> {
        if let Some(location) = self
            .icon_location
            .as_deref()
            .map(|value| expand_environment(value, env))
            .map(|value| value.trim().trim_matches('"').trim().to_string())
            .filter(|value| !value.is_empty())
        {
            let path = if is_absolute_path(&location) {
                normalize_windows_path(&location).unwrap_or(location)
            } else {
                shortcut_dir
                    .or(self.working_dir.as_deref())
                    .and_then(|directory| join_windows_path(directory, &location))
                    .unwrap_or(location)
            };
            if !path.is_empty() {
                return Some(IconSource {
                    path,
                    index: self.icon_index,
                });
            }
        }
        target.map(|path| IconSource {
            path: path.to_string(),
            index: 0,
        })
    }
}

/// Parses shortcut bytes.
///
/// Returns `None` only when the header is unusable. Damage beyond the header
/// yields a partially filled result, which still beats dropping the entry from
/// the list of applications.
pub fn parse_shortcut(bytes: &[u8]) -> Option<ShortcutInfo> {
    if bytes.len() < HEADER_SIZE {
        return None;
    }
    let declared = read_u32(bytes, 0)? as usize;
    if declared < HEADER_SIZE || bytes[4..20] != LINK_CLSID {
        return None;
    }
    let flags = read_u32(bytes, 20)?;
    let mut info = ShortcutInfo {
        icon_index: read_u32(bytes, 56).unwrap_or(0) as i32,
        link_info_untrusted: flags & FORCE_NO_LINK_INFO != 0,
        ..ShortcutInfo::default()
    };

    let mut cursor = declared.min(bytes.len());
    if flags & HAS_LINK_TARGET_ID_LIST != 0 {
        if let Some(size) = read_u16(bytes, cursor) {
            cursor = cursor.saturating_add(2 + size as usize).min(bytes.len());
        }
    }
    if flags & HAS_LINK_INFO != 0 {
        cursor = parse_link_info(bytes, cursor, &mut info);
    }
    info.target = absolute_from_link_info(&info);

    let unicode = flags & IS_UNICODE != 0;
    for flag in [
        HAS_NAME,
        HAS_RELATIVE_PATH,
        HAS_WORKING_DIR,
        HAS_ARGUMENTS,
        HAS_ICON_LOCATION,
    ] {
        if flags & flag == 0 {
            continue;
        }
        let Some((text, next)) = read_string_data(bytes, cursor, unicode) else {
            break;
        };
        cursor = next;
        let value = optional_text(&text);
        match flag {
            HAS_NAME => info.label = value,
            HAS_RELATIVE_PATH => info.relative_path = value,
            HAS_WORKING_DIR => info.working_dir = value,
            HAS_ARGUMENTS => info.arguments = value,
            _ => info.icon_location = value,
        }
    }

    parse_extra_data(bytes, cursor, &mut info);
    if info.target.is_none() {
        info.target = info
            .environment_target
            .as_deref()
            .filter(|value| is_absolute_path(value))
            .map(str::to_string);
    }
    Some(info)
}

fn parse_link_info(bytes: &[u8], start: usize, info: &mut ShortcutInfo) -> usize {
    let Some(size) = read_u32(bytes, start) else {
        return start;
    };
    if size < LINK_INFO_MIN_SIZE {
        return start;
    }
    let Some(end) = start
        .checked_add(size as usize)
        .filter(|end| *end <= bytes.len())
    else {
        return start;
    };
    let header_size = read_u32(bytes, start + 4).unwrap_or(0);
    let flags = read_u32(bytes, start + 8).unwrap_or(0);
    let local_base = read_u32(bytes, start + 16).unwrap_or(0) as usize;
    let network = read_u32(bytes, start + 20).unwrap_or(0) as usize;
    let suffix = read_u32(bytes, start + 24).unwrap_or(0) as usize;
    // The unicode offsets only exist in the extended header.
    let (local_base_unicode, suffix_unicode) = if header_size >= LINK_INFO_UNICODE_HEADER_SIZE {
        (
            read_u32(bytes, start + 28).unwrap_or(0) as usize,
            read_u32(bytes, start + 32).unwrap_or(0) as usize,
        )
    } else {
        (0, 0)
    };

    if flags & COMMON_NETWORK_RELATIVE_LINK != 0 {
        if let Some(offset) = offset_within(start, network) {
            parse_common_network_relative_link(bytes, offset, end, info);
        }
    }
    if flags & VOLUME_ID_AND_LOCAL_BASE_PATH != 0 {
        info.local_base_path = string_at(bytes, start, local_base_unicode, end, true)
            .or_else(|| string_at(bytes, start, local_base, end, false));
    }
    info.common_path_suffix = string_at(bytes, start, suffix_unicode, end, true)
        .or_else(|| string_at(bytes, start, suffix, end, false));
    end
}

fn parse_common_network_relative_link(
    bytes: &[u8],
    start: usize,
    limit: usize,
    info: &mut ShortcutInfo,
) {
    let Some(size) = read_u32(bytes, start) else {
        return;
    };
    if size < COMMON_NETWORK_RELATIVE_LINK_MIN_SIZE {
        return;
    }
    let end = start.checked_add(size as usize).unwrap_or(limit).min(limit);
    let net_name = read_u32(bytes, start + 8).unwrap_or(0);
    let device_name = read_u32(bytes, start + 12).unwrap_or(0) as usize;
    // The unicode offsets only exist in the extended structure, which the
    // format signals by placing the ANSI name after the fixed part.
    let (net_name_unicode, device_name_unicode) =
        if net_name > COMMON_NETWORK_RELATIVE_LINK_UNICODE_NET_NAME_OFFSET {
            (
                read_u32(bytes, start + 20).unwrap_or(0) as usize,
                read_u32(bytes, start + 24).unwrap_or(0) as usize,
            )
        } else {
            (0, 0)
        };
    info.net_name = string_at(bytes, start, net_name_unicode, end, true)
        .or_else(|| string_at(bytes, start, net_name as usize, end, false));
    info.device_name = string_at(bytes, start, device_name_unicode, end, true)
        .or_else(|| string_at(bytes, start, device_name, end, false));
}

fn parse_extra_data(bytes: &[u8], start: usize, info: &mut ShortcutInfo) {
    let mut cursor = start;
    while let Some(size) = read_u32(bytes, cursor) {
        if size < MINIMUM_EXTRA_DATA_BLOCK {
            return;
        }
        let Some(end) = cursor
            .checked_add(size as usize)
            .filter(|end| *end <= bytes.len())
        else {
            return;
        };
        if read_u32(bytes, cursor + 4) == Some(ENVIRONMENT_VARIABLE_DATA_BLOCK) {
            if let Some(target) = environment_block_target(bytes, cursor + 8, end) {
                info.environment_target = Some(target);
            }
        }
        cursor = end;
    }
}

/// The block stores the same path twice, ANSI followed by UTF-16LE, both fixed
/// width. The unicode copy wins because it keeps non-ASCII names intact.
fn environment_block_target(bytes: &[u8], start: usize, end: usize) -> Option<String> {
    let unicode_start = start.checked_add(ENVIRONMENT_ANSI_WIDTH)?;
    optional_text(&read_fixed_utf16(bytes, unicode_start, end))
        .or_else(|| optional_text(&read_fixed_ansi(bytes, start, end.min(unicode_start))))
}

fn read_string_data(bytes: &[u8], start: usize, unicode: bool) -> Option<(String, usize)> {
    let count = read_u16(bytes, start)? as usize;
    let body = start.checked_add(2)?;
    if count == 0 {
        return Some((String::new(), body));
    }
    // A count larger than what is left means the file ends inside this
    // string. Decoding the remainder anyway would report characters that were
    // never written, so the string is dropped and the rest of the file too.
    if unicode {
        let length = count.checked_mul(2)?;
        let end = body.checked_add(length)?;
        let slice = bytes.get(body..end)?;
        Some((String::from_utf16_lossy(&utf16_units(slice)), end))
    } else {
        let end = body.checked_add(count)?;
        let slice = bytes.get(body..end)?;
        Some((decode_ansi(slice), end))
    }
}

fn string_at(
    bytes: &[u8],
    base: usize,
    offset: usize,
    end: usize,
    unicode: bool,
) -> Option<String> {
    let start = offset_within(base, offset)?;
    let slice = bytes.get(start..end)?;
    if unicode {
        let units = utf16_units(slice);
        let terminated = units
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(units.len());
        optional_text(&String::from_utf16_lossy(&units[..terminated]))
    } else {
        let terminated = slice
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(slice.len());
        optional_text(&decode_ansi(&slice[..terminated]))
    }
}

fn read_fixed_utf16(bytes: &[u8], start: usize, end: usize) -> String {
    let Some(slice) = bytes.get(start..end) else {
        return String::new();
    };
    let units = utf16_units(slice);
    let terminated = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..terminated])
}

fn read_fixed_ansi(bytes: &[u8], start: usize, end: usize) -> String {
    let Some(slice) = bytes.get(start..end) else {
        return String::new();
    };
    let terminated = slice
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(slice.len());
    decode_ansi(&slice[..terminated])
}

fn utf16_units(bytes: &[u8]) -> Vec<u16> {
    // A trailing odd byte cannot form a character and is dropped, which is
    // what a damaged string looks like on disk anyway.
    let (pairs, _) = bytes.as_chunks::<2>();
    pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
}

/// ANSI strings are Windows code page text. Without an encoding table the
/// ASCII range decodes exactly and the rest maps to Latin-1, which keeps the
/// ASCII part of a path usable instead of discarding the field.
fn decode_ansi(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| *byte as char).collect()
}

fn optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn offset_within(base: usize, offset: usize) -> Option<usize> {
    if offset == 0 {
        return None;
    }
    base.checked_add(offset)
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let slice = bytes.get(offset..offset.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let slice = bytes.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn absolute_from_link_info(info: &ShortcutInfo) -> Option<String> {
    let suffix = info.common_path_suffix.as_deref();
    // A local path is the most specific statement about the target; the share
    // only matters when the file was created for a network location.
    info.local_base_path
        .as_deref()
        .and_then(|local| append_suffix(local, suffix))
        .or_else(|| {
            info.net_name
                .as_deref()
                .and_then(|net_name| append_suffix(net_name, suffix))
        })
        .or_else(|| {
            info.device_name
                .as_deref()
                .and_then(|device| append_suffix(device, suffix))
        })
}

fn append_suffix(base: &str, suffix: Option<&str>) -> Option<String> {
    let Some(suffix) = suffix.map(str::trim).filter(|value| !value.is_empty()) else {
        return normalize_windows_path(base);
    };
    join_windows_path(base, suffix)
}

/// True for paths that mean the same thing no matter which directory they are
/// read from: `C:\a`, `\\server\share\a` and `\a`.
pub fn is_absolute_path(value: &str) -> bool {
    NormalizedPath::parse(value).is_some_and(|path| path.is_rooted() || path.prefix().is_some())
}

/// Joins a relative Windows path onto a base directory, resolving `.` and `..`
/// through the shared path normalization. An already absolute `relative`
/// replaces the base, which is what the shell does.
pub fn join_windows_path(base: &str, relative: &str) -> Option<String> {
    let relative = relative.trim();
    if relative.is_empty() {
        return normalize_windows_path(base);
    }
    if is_absolute_path(relative) {
        return normalize_windows_path(relative);
    }
    let base = normalize_windows_path(base)?;
    let separator = if base.ends_with('\\') { "" } else { "\\" };
    normalize_windows_path(&format!("{base}{separator}{relative}"))
}

/// Replaces `%NAME%` references with the injected lookup. Unknown names stay
/// verbatim, which is also what the shell does, so a missing variable is
/// visible to the caller rather than silently becoming an empty path.
pub fn expand_environment(text: &str, env: Environment<'_>) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('%') {
        let (before, after) = rest.split_at(open);
        output.push_str(before);
        let after = &after[1..];
        match after.find('%') {
            Some(close) if close > 0 => {
                let name = &after[..close];
                match env(name) {
                    Some(value) => output.push_str(&value),
                    None => {
                        output.push('%');
                        output.push_str(name);
                        output.push('%');
                    }
                }
                rest = &after[close + 1..];
            }
            _ => {
                output.push('%');
                rest = after;
            }
        }
    }
    output.push_str(rest);
    output
}

/// The directory holding a shortcut, as a Windows path.
pub fn parent_directory(path: &str) -> Option<String> {
    let text = path.trim().replace('/', "\\");
    let cut = text.rfind('\\')?;
    if cut == 0 {
        return Some("\\".to_string());
    }
    let directory = &text[..cut];
    // Keep the separator on a drive root so `C:` and `C:\` stay distinguishable.
    if directory.len() == 2 && directory.ends_with(':') {
        return Some(format!("{directory}\\"));
    }
    normalize_windows_path(directory)
}

/// The file name of a Windows path, with the extension kept.
pub fn file_name(path: &str) -> Option<String> {
    let text = path.trim().replace('/', "\\");
    let name = text
        .rsplit_once('\\')
        .map_or(text.as_str(), |(_, name)| name);
    optional_text(name)
}

/// Title shown for a shortcut entry.
///
/// Explorer shows the shortcut's file name, so that stays first: users search
/// for what they see. The parsed label and the target's file name only step in
/// when the file name says nothing usable.
pub fn display_title(name: Option<&str>, info: &ShortcutInfo) -> Option<String> {
    name.and_then(shortcut_display_name)
        .or_else(|| info.label.as_deref().and_then(clean_display_name))
        .or_else(|| {
            info.target_name()
                .and_then(|value| clean_display_name(&value))
        })
}

/// Extra search fields for a shortcut: the name the shortcut author recorded
/// and the executable's own file name, both of which users type when the
/// visible title is a localized or abbreviated one.
pub fn search_keywords(info: &ShortcutInfo, name: Option<&str>) -> Vec<String> {
    let mut keywords: Vec<String> = Vec::new();
    let title = display_title(name, info);
    let candidates = [
        info.label.clone(),
        info.target_name(),
        info.relative_path.as_deref().and_then(file_name),
    ];
    for candidate in candidates.into_iter().flatten() {
        let Some(cleaned) = clean_display_name(&candidate) else {
            continue;
        };
        // The `.exe` spelling is a distinct query, the stem is not: it is what
        // the title already shows.
        if title.as_deref() != Some(cleaned.as_str())
            && !keywords.iter().any(|existing| existing == &cleaned)
        {
            keywords.push(cleaned);
        }
    }
    keywords
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::MAX_SCOPE_DEPTH;

    const NO_ENV: Environment<'static> = &|_| None;

    fn environment<'a>(values: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key: &str| {
            values
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| (*value).to_string())
        }
    }

    fn header(flags: u32, icon_index: i32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER_SIZE);
        bytes.extend_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
        bytes.extend_from_slice(&LINK_CLSID);
        bytes.extend_from_slice(&flags.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 24]);
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&(icon_index as u32).to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0u8; 12]);
        assert_eq!(bytes.len(), HEADER_SIZE, "header layout changed");
        bytes
    }

    fn push_u32(bytes: &mut Vec<u8>, value: u32) {
        bytes.extend_from_slice(&value.to_le_bytes());
    }

    fn push_cstr(bytes: &mut Vec<u8>, text: &str) {
        bytes.extend_from_slice(text.as_bytes());
        bytes.push(0);
    }

    /// StringData section: a 16 bit character count followed by the text.
    fn string_data(text: &str, unicode: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        if unicode {
            let units: Vec<u16> = text.encode_utf16().collect();
            bytes.extend_from_slice(&(units.len() as u16).to_le_bytes());
            for unit in units {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        } else {
            assert!(text.is_ascii(), "ANSI fixtures stay ASCII");
            bytes.extend_from_slice(&(text.len() as u16).to_le_bytes());
            push_cstr_without_nul(&mut bytes, text);
        }
        bytes
    }

    fn push_cstr_without_nul(bytes: &mut Vec<u8>, text: &str) {
        bytes.extend_from_slice(text.as_bytes());
    }

    /// LinkInfo with a local base path, in the classic 28 byte header.
    fn local_link_info(base: &str, suffix: &str) -> Vec<u8> {
        let header_size = LINK_INFO_MIN_SIZE;
        let base_offset = header_size as usize;
        let suffix_offset = base_offset + base.len() + 1;
        let mut strings = Vec::new();
        push_cstr(&mut strings, base);
        push_cstr(&mut strings, suffix);
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, header_size);
        push_u32(&mut bytes, VOLUME_ID_AND_LOCAL_BASE_PATH);
        push_u32(&mut bytes, header_size);
        push_u32(&mut bytes, base_offset as u32);
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, suffix_offset as u32);
        bytes.extend_from_slice(&strings);
        let size = bytes.len() as u32;
        bytes[0..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    /// LinkInfo pointing at a network share through a CommonNetworkRelativeLink.
    fn network_link_info(net_name: &str, device_name: &str, suffix: &str) -> Vec<u8> {
        let header_size = LINK_INFO_MIN_SIZE;
        let network_offset = header_size as usize;
        let suffix_offset = network_offset + 20 + net_name.len() + 1 + device_name.len() + 1;
        let mut network = Vec::new();
        push_u32(&mut network, 0);
        push_u32(&mut network, 1);
        push_u32(&mut network, 20);
        push_u32(&mut network, 20 + net_name.len() as u32 + 1);
        push_u32(&mut network, 0);
        push_cstr(&mut network, net_name);
        push_cstr(&mut network, device_name);
        let network_size = network.len() as u32;
        network[0..4].copy_from_slice(&network_size.to_le_bytes());

        let mut bytes = Vec::new();
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, header_size);
        push_u32(
            &mut bytes,
            VOLUME_ID_AND_LOCAL_BASE_PATH | COMMON_NETWORK_RELATIVE_LINK,
        );
        push_u32(&mut bytes, header_size);
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, network_offset as u32);
        push_u32(&mut bytes, suffix_offset as u32);
        bytes.extend_from_slice(&network);
        push_cstr(&mut bytes, suffix);
        let size = bytes.len() as u32;
        bytes[0..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    /// LinkInfo using the extended header, whose unicode offsets point at the
    /// UTF-16 copies of the base path and the suffix.
    fn unicode_local_link_info(base: &str, suffix: &str) -> Vec<u8> {
        let header_size = LINK_INFO_UNICODE_HEADER_SIZE;
        let ansi_base = header_size as usize;
        let ansi_suffix = ansi_base + base.len() + 1;
        let base_units = base.encode_utf16().count() + 1;
        let unicode_base = ansi_suffix + suffix.len() + 1;
        let unicode_suffix = unicode_base + base_units * 2;
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, header_size);
        push_u32(&mut bytes, VOLUME_ID_AND_LOCAL_BASE_PATH);
        push_u32(&mut bytes, header_size);
        push_u32(&mut bytes, ansi_base as u32);
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, ansi_suffix as u32);
        push_u32(&mut bytes, unicode_base as u32);
        push_u32(&mut bytes, unicode_suffix as u32);
        push_cstr(&mut bytes, base);
        push_cstr(&mut bytes, suffix);
        for unit in base.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        for unit in suffix.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        let size = bytes.len() as u32;
        bytes[0..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    /// EnvironmentVariableDataBlock: the same path twice, fixed width.
    fn environment_block(target: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, ENVIRONMENT_VARIABLE_DATA_BLOCK);
        let mut ansi: Vec<u8> = target.bytes().take(ENVIRONMENT_ANSI_WIDTH - 1).collect();
        ansi.resize(ENVIRONMENT_ANSI_WIDTH, 0);
        bytes.extend_from_slice(&ansi);
        let mut units: Vec<u16> = target
            .encode_utf16()
            .take(ENVIRONMENT_ANSI_WIDTH - 1)
            .collect();
        units.resize(ENVIRONMENT_ANSI_WIDTH, 0);
        for unit in units {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let size = bytes.len() as u32;
        bytes[0..4].copy_from_slice(&size.to_le_bytes());
        bytes
    }

    /// Terminator block: a size below the minimum ends the extra data section.
    fn terminator() -> Vec<u8> {
        let mut bytes = Vec::new();
        push_u32(&mut bytes, 0);
        bytes
    }

    #[test]
    fn parses_a_local_shortcut() {
        let mut bytes = header(
            HAS_LINK_INFO | HAS_NAME | HAS_WORKING_DIR | HAS_ARGUMENTS | IS_UNICODE,
            7,
        );
        bytes.extend_from_slice(&local_link_info("C:\\Windows\\System32", "notepad.exe"));
        bytes.extend_from_slice(&string_data("记事本", true));
        bytes.extend_from_slice(&string_data("C:\\Users\\jerry", true));
        bytes.extend_from_slice(&string_data("/w \"notes.txt\"", true));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(
            info.target.as_deref(),
            Some("C:\\Windows\\System32\\notepad.exe")
        );
        assert_eq!(info.label.as_deref(), Some("记事本"));
        assert_eq!(info.working_dir.as_deref(), Some("C:\\Users\\jerry"));
        assert_eq!(info.arguments.as_deref(), Some("/w \"notes.txt\""));
        assert_eq!(info.icon_index, 7);
        assert!(!info.link_info_untrusted);
        assert!(info.icon_location.is_none());
        assert_eq!(
            info.resolve_target(Some("C:\\ProgramData\\Menu"), NO_ENV)
                .as_deref(),
            Some("C:\\Windows\\System32\\notepad.exe")
        );
    }

    #[test]
    fn parses_a_unicode_link_info_and_keeps_non_ascii_paths() {
        let mut bytes = header(HAS_LINK_INFO | HAS_NAME | IS_UNICODE, 0);
        bytes.extend_from_slice(&unicode_local_link_info(
            "C:\\Program Files\\微信",
            "WeChat.exe",
        ));
        bytes.extend_from_slice(&string_data("微信", true));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(
            info.target.as_deref(),
            Some("C:\\Program Files\\微信\\WeChat.exe")
        );
        assert_eq!(info.label.as_deref(), Some("微信"));
    }

    #[test]
    fn parses_ansi_string_data() {
        let mut bytes = header(HAS_LINK_INFO | HAS_NAME | HAS_RELATIVE_PATH, 0);
        bytes.extend_from_slice(&local_link_info("C:\\Apps", "tool.exe"));
        bytes.extend_from_slice(&string_data("Tool - Shortcut", false));
        bytes.extend_from_slice(&string_data("..\\..\\..\\Apps\\tool.exe", false));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.label.as_deref(), Some("Tool - Shortcut"));
        assert_eq!(
            info.relative_path.as_deref(),
            Some("..\\..\\..\\Apps\\tool.exe")
        );
        assert_eq!(
            display_title(Some("Tool.lnk"), &info).as_deref(),
            Some("Tool")
        );
    }

    #[test]
    fn parses_a_network_share_target() {
        let mut bytes = header(HAS_LINK_INFO | IS_UNICODE, 0);
        bytes.extend_from_slice(&network_link_info(
            "\\\\fileserver\\apps",
            "Z:",
            "Editor\\edit.exe",
        ));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.net_name.as_deref(), Some("\\\\fileserver\\apps"));
        assert_eq!(info.device_name.as_deref(), Some("Z:"));
        assert_eq!(
            info.target.as_deref(),
            Some("\\\\fileserver\\apps\\Editor\\edit.exe")
        );
        assert_eq!(
            info.resolve_target(None, NO_ENV).as_deref(),
            Some("\\\\fileserver\\apps\\Editor\\edit.exe")
        );
    }

    #[test]
    fn resolves_relative_path_against_the_shortcut_directory() {
        let mut bytes = header(HAS_RELATIVE_PATH | IS_UNICODE, 0);
        bytes.extend_from_slice(&string_data(
            "..\\..\\..\\..\\..\\Windows\\notepad.exe",
            true,
        ));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert!(info.target.is_none(), "nothing absolute in the file");
        assert_eq!(
            info.resolve_target(
                Some("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs"),
                NO_ENV
            )
            .as_deref(),
            Some("C:\\Windows\\notepad.exe")
        );
        // Without a directory the relative path cannot be resolved, and the
        // caller keeps the shortcut's own path instead.
        assert_eq!(info.resolve_target(None, NO_ENV), None);
    }

    #[test]
    fn expands_the_environment_block_into_an_absolute_target() {
        let mut bytes = header(HAS_NAME | IS_UNICODE, 0);
        bytes.extend_from_slice(&string_data("WeChat", true));
        bytes.extend_from_slice(&environment_block(
            "%PROGRAMFILES%\\Tencent\\WeChat\\WeChat.exe",
        ));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(
            info.environment_target.as_deref(),
            Some("%PROGRAMFILES%\\Tencent\\WeChat\\WeChat.exe")
        );
        assert_eq!(
            info.resolve_target(None, &environment(&[("PROGRAMFILES", "C:\\Program Files")]))
                .as_deref(),
            Some("C:\\Program Files\\Tencent\\WeChat\\WeChat.exe")
        );
        // An unknown variable stays verbatim, so the target is not absolute
        // and the caller falls back to the shortcut path.
        assert_eq!(info.resolve_target(None, NO_ENV), None);
        assert_eq!(
            info.target.as_deref(),
            None,
            "the stored form keeps the variable"
        );
    }

    #[test]
    fn force_no_link_info_prefers_the_environment_block() {
        let mut bytes = header(
            HAS_LINK_INFO | FORCE_NO_LINK_INFO | HAS_NAME | IS_UNICODE,
            0,
        );
        bytes.extend_from_slice(&local_link_info("D:\\", "gone.exe"));
        bytes.extend_from_slice(&string_data("Portable", true));
        bytes.extend_from_slice(&environment_block("%LOCALAPPDATA%\\App\\app.exe"));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert!(info.link_info_untrusted);
        assert_eq!(
            info.resolve_target(
                None,
                &environment(&[("LOCALAPPDATA", "C:\\Users\\jerry\\AppData\\Local")])
            )
            .as_deref(),
            Some("C:\\Users\\jerry\\AppData\\Local\\App\\app.exe"),
            "removable media path must not win"
        );
        // Without the environment the link info is still better than nothing.
        assert_eq!(
            info.resolve_target(None, NO_ENV).as_deref(),
            Some("D:\\gone.exe")
        );
    }

    #[test]
    fn skips_a_link_target_id_list_before_the_link_info() {
        let mut bytes = header(
            HAS_LINK_TARGET_ID_LIST | HAS_LINK_INFO | HAS_NAME | IS_UNICODE,
            0,
        );
        bytes.extend_from_slice(&[0x05, 0x00]);
        bytes.extend_from_slice(&[0x1f, 0x50, 0xe0, 0x49, 0x12]);
        bytes.extend_from_slice(&local_link_info("C:\\Apps", "app.exe"));
        bytes.extend_from_slice(&string_data("App", true));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.target.as_deref(), Some("C:\\Apps\\app.exe"));
        assert_eq!(info.label.as_deref(), Some("App"));
    }

    #[test]
    fn reads_the_icon_location_and_expands_it() {
        let mut bytes = header(HAS_LINK_INFO | HAS_ICON_LOCATION | IS_UNICODE, 3);
        bytes.extend_from_slice(&local_link_info("C:\\Apps", "app.exe"));
        bytes.extend_from_slice(&string_data("%SystemRoot%\\assets\\icons.dll", true));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        let source = info
            .icon_source(
                Some("C:\\Menu"),
                info.target.as_deref(),
                &environment(&[("SystemRoot", "C:\\Windows")]),
            )
            .expect("icon source");
        assert_eq!(source.path, "C:\\Windows\\assets\\icons.dll");
        assert_eq!(source.index, 3);
    }

    #[test]
    fn falls_back_to_the_target_icon() {
        let mut bytes = header(HAS_LINK_INFO, 9);
        bytes.extend_from_slice(&local_link_info("C:\\Apps", "app.exe"));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        let source = info
            .icon_source(None, info.target.as_deref(), NO_ENV)
            .expect("icon source");
        assert_eq!(source.path, "C:\\Apps\\app.exe");
        assert_eq!(
            source.index, 0,
            "the header index belongs to an explicit icon location only"
        );
        assert_eq!(info.icon_source(None, None, NO_ENV), None);
    }

    #[test]
    fn resolves_a_relative_icon_location() {
        let mut bytes = header(HAS_ICON_LOCATION | HAS_WORKING_DIR, 1);
        bytes.extend_from_slice(&string_data("C:\\Apps", false));
        bytes.extend_from_slice(&string_data("icons\\app.ico", false));
        bytes.extend_from_slice(&terminator());

        let info = parse_shortcut(&bytes).expect("parses");
        let source = info.icon_source(None, None, NO_ENV).expect("icon source");
        assert_eq!(source.path, "C:\\Apps\\icons\\app.ico");
        assert_eq!(source.index, 1);
    }

    #[test]
    fn rejects_files_that_are_not_shortcuts() {
        assert_eq!(parse_shortcut(&[]), None);
        assert_eq!(parse_shortcut(&header(0, 0)[..HEADER_SIZE - 1]), None);
        let mut wrong_clsid = header(0, 0);
        wrong_clsid[8] = 0x99;
        assert_eq!(parse_shortcut(&wrong_clsid), None);
        let mut short_header = header(0, 0);
        short_header[0..4].copy_from_slice(&20u32.to_le_bytes());
        assert_eq!(parse_shortcut(&short_header), None);
        let text = b"PK\x03\x04 not a shortcut at all, but long enough to matter";
        assert_eq!(parse_shortcut(text), None);
    }

    #[test]
    fn a_header_only_shortcut_yields_an_empty_info() {
        let bytes = header(
            HAS_NAME
                | HAS_RELATIVE_PATH
                | HAS_WORKING_DIR
                | HAS_ARGUMENTS
                | HAS_ICON_LOCATION
                | IS_UNICODE,
            0,
        );
        let info = parse_shortcut(&bytes).expect("header is enough");
        assert_eq!(info, ShortcutInfo::default());
        assert_eq!(info.resolve_target(Some("C:\\Menu"), NO_ENV), None);
        assert_eq!(info.icon_source(Some("C:\\Menu"), None, NO_ENV), None);
    }

    #[test]
    fn truncated_sections_degrade_instead_of_failing() {
        let full = {
            let mut bytes = header(HAS_LINK_INFO | HAS_NAME | HAS_RELATIVE_PATH | IS_UNICODE, 0);
            bytes.extend_from_slice(&local_link_info("C:\\Apps", "app.exe"));
            bytes.extend_from_slice(&string_data("App", true));
            bytes.extend_from_slice(&string_data("app.exe", true));
            bytes.extend_from_slice(&terminator());
            bytes
        };
        for cut in HEADER_SIZE..full.len() {
            let info = parse_shortcut(&full[..cut]);
            assert!(info.is_some(), "truncating at {cut} lost the header");
        }
        // Cutting inside the link info still yields the strings that survived.
        let link_info_len = full.len() - HEADER_SIZE;
        let cut = HEADER_SIZE + link_info_len / 2;
        let info = parse_shortcut(&full[..cut]).expect("parses");
        assert!(info.local_base_path.is_none() || info.target.is_some());
        assert!(info.label.is_none(), "strings did not survive");
    }

    #[test]
    fn oversized_counts_are_clamped_not_followed() {
        // The declared length runs past the end of the file, so the string
        // is unusable rather than half decoded.
        let mut bytes = header(HAS_NAME | IS_UNICODE, 0);
        bytes.extend_from_slice(&u16::MAX.to_le_bytes());
        bytes.extend_from_slice(b"ab");
        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.label, None);

        let mut bytes = header(HAS_LINK_INFO, 0);
        push_u32(&mut bytes, u32::MAX);
        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.target, None);

        let mut bytes = header(HAS_LINK_INFO, 0);
        push_u32(&mut bytes, LINK_INFO_MIN_SIZE);
        push_u32(&mut bytes, LINK_INFO_MIN_SIZE);
        push_u32(&mut bytes, VOLUME_ID_AND_LOCAL_BASE_PATH);
        push_u32(&mut bytes, LINK_INFO_MIN_SIZE);
        push_u32(&mut bytes, u32::MAX);
        push_u32(&mut bytes, 0);
        push_u32(&mut bytes, u32::MAX);
        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.local_base_path, None);
    }

    #[test]
    fn ignores_unusable_link_info_and_extra_blocks() {
        // Link info smaller than its own header is skipped.
        let mut bytes = header(HAS_LINK_INFO, 0);
        push_u32(&mut bytes, 12);
        bytes.extend_from_slice(&[0u8; 12]);
        bytes.extend_from_slice(&terminator());
        assert_eq!(parse_shortcut(&bytes).expect("parses").target, None);

        // A tiny link info size that would end before its header is skipped.
        let mut bytes = header(HAS_LINK_INFO, 0);
        push_u32(&mut bytes, LINK_INFO_MIN_SIZE - 1);
        bytes.extend_from_slice(&[0u8; 64]);
        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.target, None);

        // Extra data blocks that claim more than the file holds are dropped.
        let mut bytes = header(0, 0);
        push_u32(&mut bytes, 500);
        push_u32(&mut bytes, ENVIRONMENT_VARIABLE_DATA_BLOCK);
        let info = parse_shortcut(&bytes).expect("parses");
        assert_eq!(info.environment_target, None);
    }

    #[test]
    fn random_bytes_never_panic() {
        // A deterministic xorshift, so a failure is reproducible.
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let valid_header = header(
            HAS_LINK_TARGET_ID_LIST
                | HAS_LINK_INFO
                | HAS_NAME
                | HAS_RELATIVE_PATH
                | HAS_WORKING_DIR
                | HAS_ARGUMENTS
                | HAS_ICON_LOCATION
                | IS_UNICODE,
            0,
        );
        for case in 0..400 {
            let length = (next() % 512) as usize;
            let mut bytes: Vec<u8> = (0..length).map(|_| (next() >> 33) as u8).collect();
            if case % 2 == 0 {
                // Half the cases start from a plausible header, which is how a
                // damaged shortcut actually looks on disk.
                let tail = bytes;
                bytes = valid_header.clone();
                bytes.extend_from_slice(&tail);
            }
            if let Some(info) = parse_shortcut(&bytes) {
                let env = environment(&[("SystemRoot", "C:\\Windows")]);
                let _ = info.resolve_target(Some("C:\\Menu"), &env);
                let _ = info.icon_source(Some("C:\\Menu"), info.target.as_deref(), &env);
                let _ = display_title(Some("App.lnk"), &info);
                let _ = search_keywords(&info, Some("App.lnk"));
            }
        }
    }

    #[test]
    fn joins_and_classifies_windows_paths() {
        assert!(is_absolute_path("C:\\Apps\\app.exe"));
        assert!(is_absolute_path("c:/apps/app.exe"));
        assert!(is_absolute_path("\\\\server\\share\\app.exe"));
        assert!(is_absolute_path("\\Apps\\app.exe"));
        assert!(!is_absolute_path("app.exe"));
        assert!(!is_absolute_path("..\\Apps\\app.exe"));
        assert!(!is_absolute_path(""));

        assert_eq!(
            join_windows_path("C:\\Menu\\Programs", "..\\..\\app.exe").as_deref(),
            Some("C:\\app.exe")
        );
        assert_eq!(
            join_windows_path("C:\\", "app.exe").as_deref(),
            Some("C:\\app.exe")
        );
        assert_eq!(
            join_windows_path("C:\\Menu", "D:\\other\\app.exe").as_deref(),
            Some("D:\\other\\app.exe"),
            "an absolute value replaces the base"
        );
        assert_eq!(
            join_windows_path("C:\\Menu", "  ").as_deref(),
            Some("C:\\Menu")
        );
        assert_eq!(join_windows_path("", "app.exe"), None);
        assert_eq!(
            join_windows_path("C:\\Menu", "").as_deref(),
            Some("C:\\Menu")
        );
    }

    #[test]
    fn expands_environment_references() {
        let env = environment(&[("ProgramFiles", "C:\\Program Files"), ("EMPTY", "")]);
        assert_eq!(
            expand_environment("%ProgramFiles%\\App", &env),
            "C:\\Program Files\\App"
        );
        assert_eq!(
            expand_environment("%programfiles%\\App", &env),
            "C:\\Program Files\\App",
            "variable names are case insensitive"
        );
        assert_eq!(expand_environment("%EMPTY%\\App", &env), "\\App");
        assert_eq!(
            expand_environment("%MISSING%\\App", NO_ENV),
            "%MISSING%\\App",
            "unknown names stay visible"
        );
        assert_eq!(expand_environment("100% done", NO_ENV), "100% done");
        assert_eq!(expand_environment("%", NO_ENV), "%");
        assert_eq!(expand_environment("%%", NO_ENV), "%%");
        assert_eq!(expand_environment("", NO_ENV), "");
        assert_eq!(expand_environment("plain", NO_ENV), "plain");
    }

    #[test]
    fn splits_paths_into_directory_and_file_name() {
        assert_eq!(
            parent_directory("C:\\Menu\\Programs\\App.lnk").as_deref(),
            Some("C:\\Menu\\Programs")
        );
        assert_eq!(parent_directory("C:\\App.lnk").as_deref(), Some("C:\\"));
        assert_eq!(parent_directory("\\App.lnk").as_deref(), Some("\\"));
        assert_eq!(parent_directory("App.lnk"), None);
        assert_eq!(parent_directory("  "), None);
        assert_eq!(
            parent_directory("c:/menu/app.lnk").as_deref(),
            Some("C:\\menu")
        );

        assert_eq!(file_name("C:\\Apps\\app.exe").as_deref(), Some("app.exe"));
        assert_eq!(file_name("c:/Apps/app.exe").as_deref(), Some("app.exe"));
        assert_eq!(file_name("app.exe").as_deref(), Some("app.exe"));
        assert_eq!(file_name("C:\\Apps\\"), None);
        assert_eq!(file_name("   "), None);
        assert!(MAX_LNK_BYTES >= HEADER_SIZE as u64);
    }

    #[test]
    fn prefers_the_visible_title_and_collects_keywords() {
        let mut bytes = header(HAS_LINK_INFO | HAS_NAME | IS_UNICODE, 0);
        bytes.extend_from_slice(&local_link_info(
            "C:\\Program Files\\Notepad",
            "notepad++.exe",
        ));
        bytes.extend_from_slice(&string_data("Notepad++", true));
        bytes.extend_from_slice(&terminator());
        let info = parse_shortcut(&bytes).expect("parses");

        assert_eq!(
            display_title(Some("记事本 - 快捷方式.lnk"), &info).as_deref(),
            Some("记事本"),
            "Explorer shows the file name, so that is what users search"
        );
        assert_eq!(display_title(None, &info).as_deref(), Some("Notepad++"));
        let keywords = search_keywords(&info, Some("记事本.lnk"));
        assert_eq!(keywords, vec!["Notepad++", "notepad++.exe"]);

        // A file name that says nothing falls through to the target.
        let bare = ShortcutInfo {
            target: Some("C:\\Apps\\tool.exe".into()),
            ..ShortcutInfo::default()
        };
        assert_eq!(
            display_title(Some("????.lnk"), &bare).as_deref(),
            Some("tool.exe")
        );
        assert_eq!(display_title(None, &ShortcutInfo::default()), None);
        assert_eq!(
            search_keywords(&ShortcutInfo::default(), Some("App.lnk")),
            Vec::<String>::new()
        );
    }

    /// A file system backed by real temporary files, so the scan is exercised
    /// end to end rather than only through a fake. Temporary directories live
    /// under the crate's `target/` directory, as the repository requires.
    struct FixtureFileSystem {
        values: Vec<(String, String)>,
    }

    impl FixtureFileSystem {
        fn new(values: &[(&str, &str)]) -> Self {
            Self {
                values: values
                    .iter()
                    .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                    .collect(),
            }
        }
    }

    impl ShortcutFileSystem for FixtureFileSystem {
        fn read_directory(&self, directory: &Path) -> Vec<ScanEntry> {
            LocalFileSystem.read_directory(directory)
        }

        fn read_shortcut(&self, path: &Path) -> Option<Vec<u8>> {
            LocalFileSystem.read_shortcut(path)
        }

        fn environment(&self, key: &str) -> Option<String> {
            self.values
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(key))
                .map(|(_, value)| value.clone())
        }
    }

    fn fixture_root(name: &str) -> PathBuf {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        let root = tempfile::tempdir_in(target).expect("tempdir").keep();
        let scope = root.join(name).join("Programs");
        std::fs::create_dir_all(&scope).expect("scope");
        scope
    }

    #[test]
    fn scans_a_start_menu_tree_from_disk() {
        let scope = fixture_root("scan-tree");
        let accessories = scope.join("Accessories");
        std::fs::create_dir_all(&accessories).expect("subdirectory");

        // A local shortcut with a localized name and a target to search on.
        let mut local = header(HAS_LINK_INFO | HAS_NAME | IS_UNICODE, 0);
        local.extend_from_slice(&local_link_info("C:\\Windows\\System32", "notepad.exe"));
        local.extend_from_slice(&string_data("Notepad", true));
        local.extend_from_slice(&terminator());
        std::fs::write(scope.join("记事本.lnk"), &local).expect("write");

        // A relative-path shortcut that needs its own directory to resolve:
        // the value points into the fixture tree, so the expected result can
        // be computed from the real layout instead of being hardcoded.
        let mut relative = header(HAS_RELATIVE_PATH | IS_UNICODE, 0);
        relative.extend_from_slice(&string_data("..\\bin\\cmd.exe", true));
        relative.extend_from_slice(&terminator());
        std::fs::write(accessories.join("Command Prompt.lnk"), &relative).expect("write");

        // An environment-block shortcut, resolved through the fixture env.
        let mut environment = header(HAS_NAME | IS_UNICODE, 0);
        environment.extend_from_slice(&string_data("微信", true));
        environment.extend_from_slice(&environment_block(
            "%PROGRAMFILES%\\Tencent\\WeChat\\WeChat.exe",
        ));
        environment.extend_from_slice(&terminator());
        std::fs::write(scope.join("WeChat.lnk"), &environment).expect("write");

        // Damage and non-shortcut files must not break the scan.
        std::fs::write(
            scope.join("Truncated.lnk"),
            &header(0, 0)[..HEADER_SIZE - 1],
        )
        .expect("write");
        std::fs::write(scope.join("notes.txt"), b"not a shortcut").expect("write");
        std::fs::write(scope.join("empty.lnk"), []).expect("write");

        let file_system = FixtureFileSystem::new(&[("PROGRAMFILES", "C:\\Program Files")]);
        let found = scan_shortcuts(&file_system, std::slice::from_ref(&scope));
        let titles: Vec<&str> = found.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles.len(), 5, "{titles:?}");
        assert!(titles.contains(&"记事本"));
        assert!(titles.contains(&"Command Prompt"));
        assert!(titles.contains(&"WeChat"));
        // Unparseable shortcuts keep their file name so they stay launchable.
        assert!(titles.contains(&"Truncated"));
        assert!(titles.contains(&"empty"));

        let notepad = found
            .iter()
            .find(|entry| entry.title == "记事本")
            .expect("notepad");
        assert_eq!(
            notepad.target.as_deref(),
            Some("C:\\Windows\\System32\\notepad.exe")
        );
        assert_eq!(notepad.keywords, vec!["Notepad", "notepad.exe"]);
        assert_eq!(notepad.path, scope.join("记事本.lnk"));

        let cmd = found
            .iter()
            .find(|entry| entry.title == "Command Prompt")
            .expect("cmd");
        // `..` from `Programs\Accessories` lands on the scope root.
        let expected = normalize_windows_path(&scope.join("bin").join("cmd.exe").to_string_lossy())
            .expect("expected path");
        assert_eq!(
            cmd.target.as_deref(),
            Some(expected.as_str()),
            "the relative path is resolved against the shortcut directory"
        );
        assert_eq!(cmd.keywords, vec!["cmd.exe"]);

        // Explorer shows the file name, so that is the title; the recorded
        // Chinese label becomes a search keyword instead.
        let wechat = found
            .iter()
            .find(|entry| entry.title == "WeChat")
            .expect("wechat");
        assert_eq!(
            wechat.target.as_deref(),
            Some("C:\\Program Files\\Tencent\\WeChat\\WeChat.exe")
        );
        assert_eq!(wechat.keywords, vec!["微信", "WeChat.exe"]);

        let truncated = found
            .iter()
            .find(|entry| entry.title == "Truncated")
            .expect("truncated");
        assert_eq!(truncated.target, None);
        assert!(truncated.keywords.is_empty());
    }

    #[test]
    fn de_duplicates_shortcuts_and_respects_the_depth_limit() {
        let scope = fixture_root("scan-depth");
        // The same file reached twice, which happens when both Start Menu
        // roots resolve to one location, is listed once.
        let mut bytes = header(HAS_LINK_INFO | IS_UNICODE, 0);
        bytes.extend_from_slice(&local_link_info("C:\\Apps", "tool.exe"));
        bytes.extend_from_slice(&terminator());
        std::fs::write(scope.join("Tool.lnk"), &bytes).expect("write");
        let found = scan_shortcuts(&LocalFileSystem, &[scope.clone(), scope.clone()]);
        assert_eq!(found.len(), 1, "the duplicate must be dropped");

        // A shortcut deeper than MAX_SCOPE_DEPTH below the scope is not read.
        let mut deep = scope.clone();
        for level in 0..=MAX_SCOPE_DEPTH {
            deep = deep.join(format!("Level{level}"));
            std::fs::create_dir_all(&deep).expect("level");
        }
        std::fs::write(deep.join("Deep.lnk"), &bytes).expect("write");
        // The exact bound is still scanned.
        let at_bound = scope.join("Level0");
        std::fs::write(at_bound.join("AtBound.lnk"), &bytes).expect("write");
        let found = scan_shortcuts(&LocalFileSystem, &[scope]);
        let titles: Vec<&str> = found.iter().map(|entry| entry.title.as_str()).collect();
        assert!(titles.contains(&"Tool"));
        assert!(titles.contains(&"AtBound"), "{titles:?}");
        assert!(!titles.contains(&"Deep"), "{titles:?}");
    }

    #[test]
    fn unreadable_and_oversized_files_are_skipped() {
        let scope = fixture_root("scan-read");
        let nested = scope.join("Nested");
        std::fs::create_dir_all(&nested).expect("nested");
        std::fs::write(nested.join("Good.lnk"), header(0, 0)).expect("write");
        // A directory named like a shortcut must not be opened as a file.
        std::fs::create_dir_all(scope.join("Directory.lnk")).expect("dir");
        // A file whose metadata is empty yields no bytes to parse.
        std::fs::write(scope.join("Zero.lnk"), []).expect("write");

        assert!(read_shortcut_bytes(&scope.join("Directory.lnk"), |target| {
            std::fs::File::open(target)
        })
        .is_none());
        assert!(
            read_shortcut_bytes(&scope.join("Zero.lnk"), |target| std::fs::File::open(
                target
            ))
            .is_none()
        );
        assert!(read_shortcut_bytes(&scope.join("Missing.lnk"), |target| {
            std::fs::File::open(target)
        })
        .is_none());
        let bytes = read_shortcut_bytes(&nested.join("Good.lnk"), |target| {
            std::fs::File::open(target)
        })
        .expect("header");
        assert_eq!(bytes.len(), HEADER_SIZE);
    }

    #[test]
    fn keywords_drop_duplicates_and_the_title_itself() {
        let info = ShortcutInfo {
            target: Some("C:\\Apps\\tool.exe".into()),
            label: Some("Tool".into()),
            relative_path: Some("..\\Apps\\tool.exe".into()),
            ..ShortcutInfo::default()
        };
        assert_eq!(
            search_keywords(&info, Some("Tool.lnk")),
            vec!["tool.exe".to_string()],
            "the label is already the title and repeats only once"
        );
    }
}
