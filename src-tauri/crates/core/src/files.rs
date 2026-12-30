//! File search model (M2 preparation).
//!
//! The scanner never touches the file system. It walks a *listing* the caller
//! injected — a map from a directory to the children the platform layer
//! reported — so the rules (depth, hidden files, ignored names, cycle guard,
//! entry bound) can be tested without scanning a real user directory.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fuzzy::{self, Sensitivity};

/// How deep the walker descends below a root. Depth 0 keeps the root's own
/// children, depth 1 adds their children, and so on.
pub const DEFAULT_MAX_DEPTH: usize = 6;
/// How many entries one scan collects at most. A user directory can hold far
/// more, and the panel never shows more than a screenful.
pub const DEFAULT_MAX_ENTRIES: usize = 100_000;
/// Name of the per-directory ignore file (analogous to `.gitignore` / `.rayignore`).
pub const IGNORE_FILE_NAME: &str = ".flickignore";
const MAX_IGNORE_FILE_BYTES: u64 = 64 * 1024;
const MAX_DOCUMENT_RECHECK_BYTES: u64 = 1024 * 1024;

/// Directory bundle suffixes whose internal files are opaque implementation
/// details. The bundle itself is indexed, but we do not recurse inside it.
const OPAQUE_BUNDLE_SUFFIXES: &[&str] = &[
    ".app",
    ".photoslibrary",
    ".photolibrary",
    ".framework",
    ".xcarchive",
    ".xcodeproj",
    ".xcworkspace",
    ".musiclibrary",
    ".tvlibrary",
];

fn is_opaque_bundle_dir(name: &str) -> bool {
    let lower = name.to_lowercase();
    OPAQUE_BUNDLE_SUFFIXES
        .iter()
        .any(|suffix| lower.ends_with(suffix))
}

/// Returns the user's home directory from standard environment variables.
pub fn default_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn is_windows_drive_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn expand_direct_path(query: &str) -> Option<PathBuf> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    let candidate = if trimmed == "~" {
        default_home_dir()?
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        default_home_dir()?.join(rest)
    } else if trimmed.starts_with('/')
        || is_windows_drive_path(trimmed)
        || trimmed.starts_with("\\\\")
    {
        PathBuf::from(trimmed)
    } else {
        return None;
    };
    if has_parent_traversal(&candidate) {
        return None;
    }
    Some(candidate)
}

fn file_entry_from_fs(path: PathBuf, meta: &std::fs::Metadata, depth: usize) -> FileEntry {
    let name = path
        .file_name()
        .map(|part| part.to_string_lossy().to_string())
        .filter(|part| !part.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().to_string());
    let is_dir = meta.is_dir();
    let size = if is_dir { None } else { Some(meta.len()) };
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    FileEntry {
        name,
        path,
        is_dir,
        size,
        modified,
        depth,
    }
}

/// Resolves an explicit absolute or home-relative (`~/`) path directly against
/// the filesystem without requiring the path to be inside the prebuilt index.
///
/// Returns `None` when `query` is not a direct path query (or contains `..`).
/// Returns `Some(entries)` when the query is a path: the exact file, a
/// directory's direct children, or matching siblings for a partial prefix.
pub fn resolve_direct_path(
    query: &str,
    max_children: usize,
    roots: &AuthorizedRoots,
) -> Option<Vec<FileEntry>> {
    let target = expand_direct_path(query)?;
    if roots.is_empty() {
        return Some(Vec::new());
    }
    let authorized = roots.validate(&target).is_ok()
        || (!target.exists()
            && target
                .parent()
                .is_some_and(|parent| roots.validate(parent).is_ok()));
    if !authorized {
        return Some(Vec::new());
    }
    let rows = list_direct_path(target, max_children)?;
    Some(
        rows.into_iter()
            .filter(|row| roots.validate(&row.path).is_ok())
            .collect(),
    )
}

fn list_direct_path(target: PathBuf, max_children: usize) -> Option<Vec<FileEntry>> {
    if max_children == 0 {
        return Some(Vec::new());
    }
    if let Ok(meta) = std::fs::metadata(&target) {
        if !meta.is_dir() {
            let mut results = vec![file_entry_from_fs(target.clone(), &meta, 0)];
            if let (Some(parent), Some(stem)) = (
                target.parent(),
                target
                    .file_stem()
                    .map(|part| part.to_string_lossy().to_lowercase())
                    .filter(|part| !part.is_empty()),
            ) {
                if let Ok(read_dir) = std::fs::read_dir(parent) {
                    let mut children: Vec<_> = read_dir.flatten().collect();
                    children.sort_by_key(|entry| entry.file_name());
                    for child in children {
                        if results.len() >= max_children {
                            break;
                        }
                        let child_path = child.path();
                        if child_path == target {
                            continue;
                        }
                        let name = child.file_name().to_string_lossy().to_lowercase();
                        if !name.starts_with(&stem) {
                            continue;
                        }
                        if let Ok(child_meta) = std::fs::symlink_metadata(&child_path) {
                            results.push(file_entry_from_fs(child_path, &child_meta, 0));
                        }
                    }
                }
            }
            return Some(results);
        }
        let mut results = Vec::new();
        if let Ok(read_dir) = std::fs::read_dir(&target) {
            let mut children: Vec<_> = read_dir.flatten().collect();
            children.sort_by_key(|entry| entry.file_name());
            for child in children {
                if results.len() >= max_children {
                    break;
                }
                let child_path = child.path();
                if let Ok(child_meta) = std::fs::symlink_metadata(&child_path) {
                    results.push(file_entry_from_fs(child_path, &child_meta, 1));
                }
            }
        }
        if results.is_empty() {
            results.push(file_entry_from_fs(target, &meta, 0));
        }
        return Some(results);
    }

    let parent = target.parent()?;
    let prefix = target
        .file_name()
        .map(|part| part.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if prefix.is_empty() || !parent.is_dir() {
        return Some(Vec::new());
    }
    let mut results = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(parent) {
        let mut children: Vec<_> = read_dir.flatten().collect();
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            if results.len() >= max_children {
                break;
            }
            let name = child.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with(&prefix) && !name.contains(&prefix) {
                continue;
            }
            let child_path = child.path();
            if let Ok(child_meta) = std::fs::symlink_metadata(&child_path) {
                results.push(file_entry_from_fs(child_path, &child_meta, 1));
            }
        }
    }
    Some(results)
}
/// Directory names that are never worth walking into: they are build output or
/// caches, huge, and full of files nobody launches.
pub const IGNORED_DIRECTORY_NAMES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "target",
    "build",
    "dist",
    ".gradle",
    ".idea",
    ".vscode",
    "__pycache__",
    ".venv",
    "venv",
    ".cache",
    ".Trash",
    "Library",
];

/// One child of a directory, as the platform layer reports it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedChild {
    pub name: String,
    pub is_dir: bool,
    /// Size in bytes. `None` when the platform did not report one, which is
    /// normal for a directory.
    pub size: Option<u64>,
    /// Modification time as a Unix timestamp. `None` when unknown.
    pub modified: Option<i64>,
}

impl ListedChild {
    pub fn file(name: impl Into<String>, size: u64, modified: i64) -> Self {
        ListedChild {
            name: name.into(),
            is_dir: false,
            size: Some(size),
            modified: Some(modified),
        }
    }

    pub fn directory(name: impl Into<String>, modified: i64) -> Self {
        ListedChild {
            name: name.into(),
            is_dir: true,
            size: None,
            modified: Some(modified),
        }
    }
}

/// The injected file system: a directory and the children it holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirectoryListings {
    children: BTreeMap<PathBuf, Vec<ListedChild>>,
}

impl DirectoryListings {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one directory listing. Children of a directory that is not in the
    /// map are simply unknown, which is how the walker stops descending.
    pub fn insert(&mut self, directory: impl Into<PathBuf>, children: Vec<ListedChild>) {
        let directory = normalize(directory.into());
        self.children.insert(directory, children);
    }

    pub fn children(&self, directory: &Path) -> Option<&[ListedChild]> {
        self.children
            .get(&normalize(directory.to_path_buf()))
            .map(Vec::as_slice)
    }

    pub fn roots(&self) -> Vec<&PathBuf> {
        self.children.keys().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.children.is_empty()
    }
}

/// A file or directory the search can return.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// The display name: the last path component.
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    /// How many path components the entry sits below its root. A shallow hit
    /// is usually the one the user means.
    pub depth: usize,
}

impl FileEntry {
    /// The display text for a row: the name, plus the shortened path when it
    /// adds information.
    pub fn subtitle(&self, max_width: usize) -> String {
        let parent = self
            .path
            .parent()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default();
        if parent.is_empty() {
            return String::new();
        }
        shorten_path(&display_path(&parent), max_width)
    }
}

/// Strips Windows extended-length verbatim prefixes (`\\?\` and `\\?\UNC\`)
/// for user-facing display without changing stored canonical paths.
pub fn display_path(path: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = path
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| path.strip_prefix(r"\\?\unc\"))
    {
        return std::borrow::Cow::Owned(format!(r"\\{rest}"));
    }
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        return std::borrow::Cow::Borrowed(rest);
    }
    std::borrow::Cow::Borrowed(path)
}

/// What a scan walks and how far.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanOptions {
    /// The directories to search. They are injected; the model never derives
    /// them from the environment.
    pub roots: Vec<PathBuf>,
    pub max_depth: usize,
    /// Whether names starting with `.` are collected. They are still never
    /// walked into when they are directories in `IGNORED_DIRECTORY_NAMES`.
    pub include_hidden: bool,
    pub max_entries: usize,
    /// Extra ignore rules. `None` keeps the historical behaviour: only the
    /// built-in ignored directory names are skipped.
    pub ignore_rules: Option<IgnoreRules>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            roots: Vec::new(),
            max_depth: DEFAULT_MAX_DEPTH,
            include_hidden: false,
            max_entries: DEFAULT_MAX_ENTRIES,
            ignore_rules: None,
        }
    }
}

impl ScanOptions {
    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        ScanOptions {
            roots,
            ..Self::default()
        }
    }
}

/// Removes a trailing separator and collapses an empty path, so a root written
/// as `/Users/jerry/` and one written as `/Users/jerry` are the same key.
pub fn normalize(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().to_string();
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return PathBuf::from(if text.starts_with('\\') { "\\" } else { "/" });
    }
    // A bare drive letter means "the current directory on C:", not its root,
    // so the separator has to stay: `C:\` and `C:` are different places.
    let drive = trimmed.strip_prefix(r"\\?\").unwrap_or(trimmed);
    if drive.len() == 2 && drive.ends_with(':') && text != trimmed {
        return PathBuf::from(text);
    }
    PathBuf::from(trimmed)
}

/// The path separator a display path uses. Windows style wins when the path
/// has no forward slash, so a UNC path is not mixed with `/`.
fn separator_of(path: &str) -> char {
    if path.contains('\\') && !path.contains('/') {
        '\\'
    } else {
        '/'
    }
}

/// Shortens a value to `max_width` characters by dropping characters from the
/// middle, keeping the head and the tail. The tail is what identifies a file
/// (the extension), the head is what identifies the folder.
pub fn elide_middle(value: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    let characters: Vec<char> = value.chars().collect();
    if characters.len() <= max_width {
        return value.to_string();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let head = (max_width - 1) / 2;
    let tail = max_width - 1 - head;
    let mut result: String = characters[..head].iter().collect();
    result.push('…');
    result.extend(characters[characters.len() - tail..].iter());
    result
}

/// Shortens a path for display: the last segments are kept whole, the leading
/// ones are replaced by a single ellipsis, and the result never exceeds
/// `max_width` characters.
///
/// `/Users/jerry/Project/flickdash/src/main.rs` at width 24 becomes
/// `…/flickdash/src/main.rs`.
pub fn shorten_path(path: &str, max_width: usize) -> String {
    if max_width == 0 {
        return String::new();
    }
    if path.chars().count() <= max_width {
        return path.to_string();
    }
    // Below three characters there is no room for an ellipsis, a separator and
    // a meaningful segment, so the whole path is elided instead.
    if max_width <= 2 {
        return elide_middle(path, max_width);
    }
    let separator = separator_of(path);
    let segments: Vec<&str> = path
        .split(separator)
        .filter(|value| !value.is_empty())
        .collect();
    let Some(last) = segments.last().copied() else {
        return elide_middle(path, max_width);
    };
    // Two characters are reserved for the leading ellipsis and its separator.
    let mut budget = max_width - 2;
    let mut kept: Vec<&str> = Vec::new();
    for segment in segments.iter().rev() {
        let cost = segment.chars().count() + usize::from(!kept.is_empty());
        if cost > budget {
            break;
        }
        kept.push(segment);
        budget -= cost;
    }
    if kept.is_empty() {
        // Even the last segment is too long, so it is elided on its own.
        return elide_middle(last, max_width);
    }
    kept.reverse();
    if kept.len() == segments.len() {
        // Everything fit once the duplicated separators were dropped. The
        // leading separators of an absolute (or UNC) path are kept, otherwise
        // "/Users/x" would come back as "Users/x".
        let prefix: String = path
            .chars()
            .take_while(|value| *value == '/' || *value == '\\')
            .collect();
        return format!("{prefix}{}", kept.join(&separator.to_string()));
    }
    format!("…{}{}", separator, kept.join(&separator.to_string()))
}

/// Whether a directory name is skipped by the walker.
pub fn is_ignored_directory(name: &str) -> bool {
    IGNORED_DIRECTORY_NAMES
        .iter()
        .any(|ignored| ignored.eq_ignore_ascii_case(name))
}

/// Whether a name is hidden (a dotfile on Unix, a name with the hidden
/// attribute on Windows is reported the same way by the platform layer).
pub fn is_hidden(name: &str) -> bool {
    name.starts_with('.')
}

/// Joins a root and a child name with the separator the root already uses.
fn join(root: &Path, name: &str) -> PathBuf {
    let text = root.to_string_lossy().to_string();
    if text.is_empty() {
        return PathBuf::from(name);
    }
    let separator = if text.contains('\\') && !text.contains('/') {
        "\\"
    } else {
        "/"
    };
    let trimmed = text.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return PathBuf::from(format!("{text}{name}"));
    }
    PathBuf::from(format!("{trimmed}{separator}{name}"))
}

/// Walks the injected listings and collects the entries.
///
/// Breadth-first, so a shallow hit is collected before a deep one and the
/// entry bound drops the deepest files rather than the ones near a root. A
/// directory that appears again below itself (a symlink loop in the real file
/// system) is only walked once.
pub fn scan(listings: &DirectoryListings, options: &ScanOptions) -> FileIndex {
    let mut entries: Vec<FileEntry> = Vec::new();
    let mut visited: Vec<PathBuf> = Vec::new();
    let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();

    for root in &options.roots {
        let root = normalize(root.clone());
        queue.push_back((root, 0));
    }

    while let Some((directory, depth)) = queue.pop_front() {
        if entries.len() >= options.max_entries {
            break;
        }
        if visited.contains(&directory) {
            continue;
        }
        visited.push(directory.clone());
        let Some(children) = listings.children(&directory) else {
            continue;
        };
        // A stable child order keeps the collected order independent of the
        // order the platform reported names in.
        let mut children: Vec<&ListedChild> = children.iter().collect();
        children.sort_by_cached_key(|child| child.name.to_lowercase());
        let mut next_level: Vec<(PathBuf, usize)> = Vec::new();
        for child in children {
            if entries.len() >= options.max_entries {
                break;
            }
            if !options.include_hidden && is_hidden(&child.name) {
                continue;
            }
            if child.name.trim().is_empty() || child.name.contains(['/', '\\']) {
                // A name with a separator is not a name. Skipping it keeps a
                // hostile listing from smuggling a path into the index.
                continue;
            }
            let path = join(&directory, &child.name);
            if child.is_dir {
                if is_ignored_directory(&child.name) {
                    continue;
                }
                if options
                    .ignore_rules
                    .as_ref()
                    .is_some_and(|rules| rules.is_ignored(&child.name, true))
                {
                    continue;
                }
                entries.push(FileEntry {
                    name: child.name.clone(),
                    path: path.clone(),
                    is_dir: true,
                    size: child.size,
                    modified: child.modified,
                    depth,
                });
                if depth < options.max_depth {
                    next_level.push((path, depth + 1));
                }
                continue;
            }
            if options
                .ignore_rules
                .as_ref()
                .is_some_and(|rules| rules.is_ignored(&child.name, false))
            {
                continue;
            }
            entries.push(FileEntry {
                name: child.name.clone(),
                path,
                is_dir: false,
                size: child.size,
                modified: child.modified,
                depth,
            });
        }
        // Breadth-first: the whole level is collected before descending, and
        // the roots keep the order the caller gave them.
        queue.extend(next_level);
    }

    FileIndex::new(entries)
}

// ---------------------------------------------------------------------------
// Authorized roots, ignore rules and incremental merge (M2 preconditions)
// ---------------------------------------------------------------------------

/// Why a path was rejected by [`AuthorizedRoots`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RootError {
    /// The path contains a parent traversal segment (`..`).
    Traversal,
    /// The path or root could not be resolved on disk.
    Unresolvable { message: String },
    /// A root was a symlink whose real target lies outside every allowed root.
    SymlinkRoot { path: PathBuf },
    /// The resolved real path lies outside every authorized root.
    OutsideRoot { path: PathBuf },
    /// No authorized roots were configured.
    NoRoots,
}

/// One direct child returned by a platform directory lister during real-disk
/// indexing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeDirEntry {
    pub name: String,
    pub is_dir: bool,
    /// True for symlinks and non-cloud reparse points (such as Windows
    /// junctions) that require canonicalization checks and must not be
    /// recursively entered.
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    /// Optional filesystem directory ID (on Windows NTFS, the 64-bit File
    /// Reference Number used by the USN change journal).
    pub file_id: Option<u64>,
}

/// Platform-injectable directory enumerator used by [`scan_authorized_dirs_with`]
/// and [`refresh_authorized_dirs_with`].
pub trait DirLister {
    fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>>;

    fn dir_file_id(&self, _dir: &Path) -> Option<u64> {
        None
    }
}

/// Default cross-platform [`DirLister`] backed by `std::fs::read_dir`.
#[derive(Debug, Clone, Copy, Default)]
pub struct StdDirLister;

impl DirLister for StdDirLister {
    fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>> {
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
            let is_hidden = is_hidden(&name);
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
            entries.push(NativeDirEntry {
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
}

/// Output of a full authorized-directory scan, including directory file IDs
/// collected for NTFS USN incremental catch-up.
#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub index: FileIndex,
    pub dir_ids: HashMap<u64, PathBuf>,
}

/// Output of an incremental directory-level refresh.
#[derive(Debug, Clone, Default)]
pub struct RefreshOutcome {
    pub index: FileIndex,
    pub dir_ids: HashMap<u64, PathBuf>,
    pub changed: bool,
    pub removed_paths: Vec<PathBuf>,
    pub upserted_entries: Vec<FileEntry>,
    pub removed_dir_frns: Vec<u64>,
    pub upserted_dir_ids: Vec<(u64, PathBuf)>,
}

fn is_safe_child_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}

type ResolvedChild = (FileEntry, Option<u64>, bool);

fn resolve_child_entry(
    canonical_root: &Path,
    canonical_dir: &Path,
    child: &NativeDirEntry,
    depth: usize,
    dir_rules: &IgnoreRules,
    options: &ScanOptions,
) -> Option<ResolvedChild> {
    if !is_safe_child_name(&child.name) {
        return None;
    }
    if !options.include_hidden && (child.is_hidden || is_hidden(&child.name)) {
        return None;
    }
    let candidate = canonical_dir.join(&child.name);
    if has_parent_traversal(&candidate) {
        return None;
    }
    let (resolved_path, is_dir, size, modified) = if child.is_symlink {
        let target = std::fs::canonicalize(&candidate).ok()?;
        if !target.starts_with(canonical_root) {
            return None;
        }
        let meta = std::fs::metadata(&target).ok();
        let target_is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(child.is_dir);
        let target_size = meta.as_ref().filter(|m| !m.is_dir()).map(|m| m.len());
        let target_modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64);
        (target, target_is_dir, target_size, target_modified)
    } else {
        (candidate, child.is_dir, child.size, child.modified)
    };
    if dir_rules.is_ignored(&child.name, is_dir) {
        return None;
    }
    let entry = FileEntry {
        name: child.name.clone(),
        path: resolved_path,
        is_dir,
        size,
        modified,
        depth,
    };
    let should_recurse = is_dir && !child.is_symlink && !is_opaque_bundle_dir(&child.name);
    let dir_frn = if should_recurse { child.file_id } else { None };
    Some((entry, dir_frn, should_recurse))
}

fn effective_dir_rules(
    canonical_root: &Path,
    dir: &Path,
    base_rules: &IgnoreRules,
    include_dir_ignore: bool,
) -> Option<IgnoreRules> {
    let rel = dir.strip_prefix(canonical_root).ok()?;
    let mut current = canonical_root.to_path_buf();
    let mut rules = match load_flickignore(&current, 1_000) {
        Some(extra) if !extra.is_empty() => base_rules.merged_with(&extra),
        _ => base_rules.clone(),
    };
    let mut depth = 0usize;
    for component in rel.components() {
        let Component::Normal(segment) = component else {
            return None;
        };
        let name = segment.to_string_lossy();
        if is_opaque_bundle_dir(&name) || rules.is_ignored(&name, true) {
            return None;
        }
        current.push(segment);
        depth += 1;
        let is_target = current == dir;
        if !is_target || include_dir_ignore {
            let priority = 1_000 + (depth as i32).saturating_mul(1_000);
            if let Some(extra) = load_flickignore(&current, priority) {
                if !extra.is_empty() {
                    rules = rules.merged_with(&extra);
                }
            }
        }
    }
    Some(rules)
}

/// Walks real directories strictly within `roots`, respecting `rules` and
/// `options` (depth and entry limits).
///
/// Returns an empty [`FileIndex`] without touching disk when `roots` is empty.
/// Entries containing `..` or symlinks escaping their authorized root are
/// silently skipped.
pub fn scan_authorized_dirs(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
) -> FileIndex {
    scan_authorized_dirs_with(roots, rules, options, &StdDirLister).index
}

/// Walks real directories strictly within `roots` using a platform-provided
/// [`DirLister`], returning both the [`FileIndex`] and the NTFS directory FRN
/// mapping (when supplied by `lister`).
pub fn scan_authorized_dirs_with<L: DirLister>(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
    lister: &L,
) -> ScanResult {
    if roots.is_empty() || options.max_entries == 0 {
        return ScanResult::default();
    }
    let mut entries = Vec::new();
    let mut dir_ids = HashMap::new();
    let mut truncated = false;
    let mut queue: std::collections::VecDeque<(PathBuf, PathBuf, usize, IgnoreRules)> =
        std::collections::VecDeque::new();
    for root in roots.roots() {
        if has_parent_traversal(root) {
            continue;
        }
        let Ok(canonical_root) = std::fs::canonicalize(root) else {
            continue;
        };
        if &canonical_root != root || !canonical_root.is_dir() {
            continue;
        }
        if let Some(frn) = lister.dir_file_id(&canonical_root) {
            dir_ids.insert(frn, canonical_root.clone());
        }
        queue.push_back((canonical_root.clone(), canonical_root, 0, rules.clone()));
    }
    // Breadth-first traversal indexes shallow files across every top-level
    // folder before descending deeply into any single huge subdirectory.
    while let Some((canonical_root, dir, depth, base_rules)) = queue.pop_front() {
        if entries.len() >= options.max_entries {
            truncated = true;
            break;
        }
        if depth > options.max_depth {
            truncated = true;
            continue;
        }
        let Some(mut children) = lister.list_dir(&dir) else {
            continue;
        };
        let has_ignore_file = children
            .iter()
            .any(|child| !child.is_dir && child.name == IGNORE_FILE_NAME);
        let dir_rules = if has_ignore_file {
            match load_flickignore(&dir, 1_000 + (depth as i32).saturating_mul(1_000)) {
                Some(extra) if !extra.is_empty() => base_rules.merged_with(&extra),
                _ => base_rules,
            }
        } else {
            base_rules
        };
        children.sort_by(|left, right| left.name.cmp(&right.name));
        for child in children {
            if entries.len() >= options.max_entries {
                truncated = true;
                break;
            }
            let Some((entry, dir_frn, should_recurse)) = resolve_child_entry(
                &canonical_root,
                &dir,
                &child,
                depth + 1,
                &dir_rules,
                options,
            ) else {
                continue;
            };
            let entry_path = entry.path.clone();
            if let Some(frn) = dir_frn {
                dir_ids.insert(frn, entry_path.clone());
            }
            entries.push(entry);
            if should_recurse {
                if depth + 1 < options.max_depth {
                    queue.push_back((
                        canonical_root.clone(),
                        entry_path,
                        depth + 1,
                        dir_rules.clone(),
                    ));
                } else {
                    truncated = true;
                }
            }
        }
    }
    ScanResult {
        index: FileIndex::with_truncated(entries, truncated),
        dir_ids,
    }
}

/// Incrementally refreshes only `changed_dirs` inside `existing`, keeping
/// untouched subdirectories and their subtrees intact while walking newly
/// created or replaced subdirectories.
#[cfg(test)]
fn refresh_authorized_dirs_reference<L: DirLister>(
    existing: &FileIndex,
    existing_dir_ids: &HashMap<u64, PathBuf>,
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
    changed_dirs: &[PathBuf],
    lister: &L,
) -> RefreshOutcome {
    if roots.is_empty() || options.max_entries == 0 || changed_dirs.is_empty() {
        return RefreshOutcome {
            index: existing.clone(),
            dir_ids: existing_dir_ids.clone(),
            changed: false,
            ..RefreshOutcome::default()
        };
    }

    let mut canonical_roots = Vec::new();
    for root in roots.roots() {
        if has_parent_traversal(root) {
            continue;
        }
        let Ok(canonical_root) = std::fs::canonicalize(root) else {
            continue;
        };
        if &canonical_root == root && canonical_root.is_dir() {
            canonical_roots.push(canonical_root);
        }
    }
    if canonical_roots.is_empty() {
        return RefreshOutcome {
            index: existing.clone(),
            dir_ids: existing_dir_ids.clone(),
            changed: false,
            ..RefreshOutcome::default()
        };
    }

    let mut targets: Vec<(PathBuf, PathBuf, usize)> = Vec::new();
    let mut seen_targets: HashSet<PathBuf> = HashSet::new();
    for raw_dir in changed_dirs {
        let normalized = normalize(raw_dir.clone());
        let Some(owner) = canonical_roots
            .iter()
            .filter(|root| normalized.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())
        else {
            continue;
        };
        let Ok(rel) = normalized.strip_prefix(owner) else {
            continue;
        };
        let dir_depth = rel.components().count();
        if dir_depth >= options.max_depth {
            continue;
        }
        if seen_targets.insert(normalized.clone()) {
            targets.push((owner.clone(), normalized, dir_depth));
        }
    }
    if targets.is_empty() {
        return RefreshOutcome {
            index: existing.clone(),
            dir_ids: existing_dir_ids.clone(),
            changed: false,
            ..RefreshOutcome::default()
        };
    }
    targets.sort_by_key(|(_, dir, _)| dir.as_os_str().len());

    let mut entries_by_path: HashMap<PathBuf, FileEntry> = existing
        .iter()
        .map(|entry| (entry.path.clone(), entry))
        .collect();
    let mut dir_ids = existing_dir_ids.clone();
    let mut path_to_frn: HashMap<PathBuf, u64> = dir_ids
        .iter()
        .map(|(&frn, path)| (path.clone(), frn))
        .collect();

    let mut removed_paths: HashSet<PathBuf> = HashSet::new();
    let mut upserted_paths: HashSet<PathBuf> = HashSet::new();
    let mut removed_dir_frns: HashSet<u64> = HashSet::new();
    let mut upserted_dir_frns: HashSet<u64> = HashSet::new();
    let mut truncated = existing.is_truncated();
    let mut rewalked_roots: Vec<PathBuf> = Vec::new();
    let mut new_subdirs: VecDeque<(PathBuf, PathBuf, usize, IgnoreRules)> = VecDeque::new();

    let remove_subtree = |prefix: &Path,
                          include_self: bool,
                          entries_by_path: &mut HashMap<PathBuf, FileEntry>,
                          dir_ids: &mut HashMap<u64, PathBuf>,
                          path_to_frn: &mut HashMap<PathBuf, u64>,
                          removed_paths: &mut HashSet<PathBuf>,
                          upserted_paths: &mut HashSet<PathBuf>,
                          removed_dir_frns: &mut HashSet<u64>,
                          upserted_dir_frns: &mut HashSet<u64>| {
        let doomed: Vec<PathBuf> = entries_by_path
            .keys()
            .filter(|path| {
                if include_self {
                    path.starts_with(prefix)
                } else {
                    *path != prefix && path.starts_with(prefix)
                }
            })
            .cloned()
            .collect();
        for path in doomed {
            entries_by_path.remove(&path);
            upserted_paths.remove(&path);
            removed_paths.insert(path.clone());
            if let Some(frn) = path_to_frn.remove(&path) {
                dir_ids.remove(&frn);
                upserted_dir_frns.remove(&frn);
                removed_dir_frns.insert(frn);
            }
        }
    };

    for root in &canonical_roots {
        if !path_to_frn.contains_key(root) {
            if let Some(frn) = lister.dir_file_id(root) {
                dir_ids.insert(frn, root.clone());
                path_to_frn.insert(root.clone(), frn);
                upserted_dir_frns.insert(frn);
                removed_dir_frns.remove(&frn);
            }
        }
    }

    for (canonical_root, dir, dir_depth) in targets {
        if rewalked_roots
            .iter()
            .any(|ancestor| dir.starts_with(ancestor))
        {
            continue;
        }
        let Some(raw_children) = lister.list_dir(&dir) else {
            let include_self = dir != canonical_root;
            remove_subtree(
                &dir,
                include_self,
                &mut entries_by_path,
                &mut dir_ids,
                &mut path_to_frn,
                &mut removed_paths,
                &mut upserted_paths,
                &mut removed_dir_frns,
                &mut upserted_dir_frns,
            );
            continue;
        };
        let has_ignore_file = raw_children
            .iter()
            .any(|child| !child.is_dir && child.name == IGNORE_FILE_NAME);
        let Some(dir_rules) = effective_dir_rules(&canonical_root, &dir, rules, has_ignore_file)
        else {
            let include_self = dir != canonical_root;
            remove_subtree(
                &dir,
                include_self,
                &mut entries_by_path,
                &mut dir_ids,
                &mut path_to_frn,
                &mut removed_paths,
                &mut upserted_paths,
                &mut removed_dir_frns,
                &mut upserted_dir_frns,
            );
            continue;
        };

        let mut sorted_children = raw_children;
        sorted_children.sort_by(|left, right| left.name.cmp(&right.name));

        let mut resolved_children: HashMap<PathBuf, ResolvedChild> = HashMap::new();
        for child in &sorted_children {
            if let Some((entry, dir_frn, should_recurse)) = resolve_child_entry(
                &canonical_root,
                &dir,
                child,
                dir_depth + 1,
                &dir_rules,
                options,
            ) {
                resolved_children.insert(entry.path.clone(), (entry, dir_frn, should_recurse));
            }
        }

        let existing_direct: Vec<(PathBuf, bool)> = entries_by_path
            .values()
            .filter(|entry| entry.path.parent() == Some(dir.as_path()))
            .map(|entry| (entry.path.clone(), entry.is_dir))
            .collect();

        for (old_path, old_is_dir) in existing_direct {
            if !resolved_children.contains_key(&old_path) {
                if old_is_dir {
                    remove_subtree(
                        &old_path,
                        true,
                        &mut entries_by_path,
                        &mut dir_ids,
                        &mut path_to_frn,
                        &mut removed_paths,
                        &mut upserted_paths,
                        &mut removed_dir_frns,
                        &mut upserted_dir_frns,
                    );
                } else {
                    entries_by_path.remove(&old_path);
                    upserted_paths.remove(&old_path);
                    removed_paths.insert(old_path);
                }
            }
        }

        let mut ordered_resolved: Vec<(PathBuf, ResolvedChild)> =
            resolved_children.into_iter().collect();
        ordered_resolved.sort_by(|left, right| left.0.cmp(&right.0));

        for (child_path, (new_entry, new_frn, should_recurse)) in ordered_resolved {
            let old_entry = entries_by_path.get(&child_path).cloned();
            match old_entry {
                Some(old) if old.is_dir && new_entry.is_dir => {
                    let old_frn = path_to_frn.get(&child_path).copied();
                    let replaced_dir = matches!((old_frn, new_frn), (Some(a), Some(b)) if a != b);
                    if replaced_dir || has_ignore_file {
                        remove_subtree(
                            &child_path,
                            true,
                            &mut entries_by_path,
                            &mut dir_ids,
                            &mut path_to_frn,
                            &mut removed_paths,
                            &mut upserted_paths,
                            &mut removed_dir_frns,
                            &mut upserted_dir_frns,
                        );
                        if entries_by_path.len() < options.max_entries {
                            entries_by_path.insert(child_path.clone(), new_entry);
                            removed_paths.remove(&child_path);
                            upserted_paths.insert(child_path.clone());
                            if let Some(frn) = new_frn {
                                dir_ids.insert(frn, child_path.clone());
                                path_to_frn.insert(child_path.clone(), frn);
                                removed_dir_frns.remove(&frn);
                                upserted_dir_frns.insert(frn);
                            }
                            if should_recurse && dir_depth + 1 < options.max_depth {
                                rewalked_roots.push(child_path.clone());
                                new_subdirs.push_back((
                                    canonical_root.clone(),
                                    child_path,
                                    dir_depth + 1,
                                    dir_rules.clone(),
                                ));
                            } else if should_recurse {
                                truncated = true;
                            }
                        } else {
                            truncated = true;
                        }
                    } else {
                        if old != new_entry {
                            entries_by_path.insert(child_path.clone(), new_entry);
                            removed_paths.remove(&child_path);
                            upserted_paths.insert(child_path.clone());
                        }
                        if let Some(frn) = new_frn {
                            if old_frn != Some(frn) {
                                dir_ids.insert(frn, child_path.clone());
                                path_to_frn.insert(child_path, frn);
                                removed_dir_frns.remove(&frn);
                                upserted_dir_frns.insert(frn);
                            }
                        }
                    }
                }
                Some(old) if !old.is_dir && !new_entry.is_dir => {
                    if old != new_entry {
                        entries_by_path.insert(child_path.clone(), new_entry);
                        removed_paths.remove(&child_path);
                        upserted_paths.insert(child_path);
                    }
                }
                Some(old) => {
                    if old.is_dir {
                        remove_subtree(
                            &child_path,
                            true,
                            &mut entries_by_path,
                            &mut dir_ids,
                            &mut path_to_frn,
                            &mut removed_paths,
                            &mut upserted_paths,
                            &mut removed_dir_frns,
                            &mut upserted_dir_frns,
                        );
                    } else {
                        entries_by_path.remove(&child_path);
                    }
                    if entries_by_path.len() < options.max_entries {
                        entries_by_path.insert(child_path.clone(), new_entry);
                        removed_paths.remove(&child_path);
                        upserted_paths.insert(child_path.clone());
                        if let Some(frn) = new_frn {
                            dir_ids.insert(frn, child_path.clone());
                            path_to_frn.insert(child_path.clone(), frn);
                            removed_dir_frns.remove(&frn);
                            upserted_dir_frns.insert(frn);
                        }
                        if should_recurse && dir_depth + 1 < options.max_depth {
                            rewalked_roots.push(child_path.clone());
                            new_subdirs.push_back((
                                canonical_root.clone(),
                                child_path,
                                dir_depth + 1,
                                dir_rules.clone(),
                            ));
                        } else if should_recurse {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
                None => {
                    if entries_by_path.len() >= options.max_entries {
                        truncated = true;
                        continue;
                    }
                    entries_by_path.insert(child_path.clone(), new_entry);
                    removed_paths.remove(&child_path);
                    upserted_paths.insert(child_path.clone());
                    if let Some(frn) = new_frn {
                        dir_ids.insert(frn, child_path.clone());
                        path_to_frn.insert(child_path.clone(), frn);
                        removed_dir_frns.remove(&frn);
                        upserted_dir_frns.insert(frn);
                    }
                    if should_recurse && dir_depth + 1 < options.max_depth {
                        rewalked_roots.push(child_path.clone());
                        new_subdirs.push_back((
                            canonical_root.clone(),
                            child_path,
                            dir_depth + 1,
                            dir_rules.clone(),
                        ));
                    } else if should_recurse {
                        truncated = true;
                    }
                }
            }
        }
    }

    while let Some((canonical_root, dir, depth, base_rules)) = new_subdirs.pop_front() {
        if entries_by_path.len() >= options.max_entries {
            truncated = true;
            break;
        }
        if depth >= options.max_depth {
            truncated = true;
            continue;
        }
        let Some(mut children) = lister.list_dir(&dir) else {
            continue;
        };
        let has_ignore_file = children
            .iter()
            .any(|child| !child.is_dir && child.name == IGNORE_FILE_NAME);
        let dir_rules = if has_ignore_file {
            match load_flickignore(&dir, 1_000 + (depth as i32).saturating_mul(1_000)) {
                Some(extra) if !extra.is_empty() => base_rules.merged_with(&extra),
                _ => base_rules,
            }
        } else {
            base_rules
        };
        children.sort_by(|left, right| left.name.cmp(&right.name));
        for child in children {
            if entries_by_path.len() >= options.max_entries {
                truncated = true;
                break;
            }
            let Some((entry, dir_frn, should_recurse)) = resolve_child_entry(
                &canonical_root,
                &dir,
                &child,
                depth + 1,
                &dir_rules,
                options,
            ) else {
                continue;
            };
            let entry_path = entry.path.clone();
            entries_by_path.insert(entry_path.clone(), entry);
            removed_paths.remove(&entry_path);
            upserted_paths.insert(entry_path.clone());
            if let Some(frn) = dir_frn {
                dir_ids.insert(frn, entry_path.clone());
                path_to_frn.insert(entry_path.clone(), frn);
                removed_dir_frns.remove(&frn);
                upserted_dir_frns.insert(frn);
            }
            if should_recurse {
                if depth + 1 < options.max_depth {
                    new_subdirs.push_back((
                        canonical_root.clone(),
                        entry_path,
                        depth + 1,
                        dir_rules.clone(),
                    ));
                } else {
                    truncated = true;
                }
            }
        }
    }

    let changed = !removed_paths.is_empty()
        || !upserted_paths.is_empty()
        || !removed_dir_frns.is_empty()
        || !upserted_dir_frns.is_empty();
    if !changed {
        return RefreshOutcome {
            index: existing.clone(),
            dir_ids,
            changed: false,
            ..RefreshOutcome::default()
        };
    }

    let upserted_entries: Vec<FileEntry> = upserted_paths
        .iter()
        .filter_map(|path| entries_by_path.get(path).cloned())
        .collect();
    let upserted_dir_ids: Vec<(u64, PathBuf)> = upserted_dir_frns
        .iter()
        .filter_map(|frn| dir_ids.get(frn).map(|path| (*frn, path.clone())))
        .collect();
    let mut all_entries: Vec<FileEntry> = Vec::with_capacity(entries_by_path.len());
    for entry in existing.iter() {
        if let Some(updated) = entries_by_path.remove(&entry.path) {
            all_entries.push(updated);
        }
    }
    let mut newly_added: Vec<FileEntry> = entries_by_path.into_values().collect();
    newly_added.sort_by(|left, right| left.path.cmp(&right.path));
    all_entries.extend(newly_added);

    RefreshOutcome {
        index: FileIndex::with_truncated(all_entries, truncated),
        dir_ids,
        changed: true,
        removed_paths: removed_paths.into_iter().collect(),
        upserted_entries,
        removed_dir_frns: removed_dir_frns.into_iter().collect(),
        upserted_dir_ids,
    }
}

/// A working overlay over the existing index: removed paths are tombstoned
/// lazily and touched entries live in memory until the refresh commits.
struct RefreshView<'a> {
    index: &'a FileIndex,
    removed: HashSet<PathBuf>,
    upserts: HashMap<PathBuf, FileEntry>,
    upserted_paths: HashSet<PathBuf>,
    live: usize,
}

impl<'a> RefreshView<'a> {
    fn new(index: &'a FileIndex) -> Self {
        Self {
            index,
            removed: HashSet::new(),
            upserts: HashMap::new(),
            upserted_paths: HashSet::new(),
            live: index.len(),
        }
    }

    fn base_live(&self, path: &Path) -> bool {
        !self.removed.contains(path) && self.index.find(path).is_some()
    }

    fn is_live(&self, path: &Path) -> bool {
        self.upserts.contains_key(path) || self.base_live(path)
    }

    fn lookup(&self, path: &Path) -> Option<FileEntry> {
        if let Some(entry) = self.upserts.get(path) {
            return Some(entry.clone());
        }
        if self.removed.contains(path) {
            return None;
        }
        self.index.find(path)
    }

    fn len(&self) -> usize {
        self.live
    }

    fn touch(&mut self, entry: FileEntry) {
        let path = entry.path.clone();
        let was_live = self.is_live(&path);
        self.removed.remove(&path);
        self.upserted_paths.insert(path.clone());
        self.upserts.insert(path, entry);
        if !was_live {
            self.live += 1;
        }
    }

    fn remove(&mut self, path: &Path) {
        if !self.is_live(path) {
            return;
        }
        let was_base = self.base_live(path);
        let owned = path.to_path_buf();
        self.upserts.remove(&owned);
        self.upserted_paths.remove(&owned);
        if was_base {
            self.removed.insert(owned);
        }
        self.live -= 1;
    }

    fn direct_children(&self, dir: &Path) -> Vec<(PathBuf, bool)> {
        let mut children: HashMap<PathBuf, bool> =
            self.index.children_paths(dir).into_iter().collect();
        for (path, entry) in &self.upserts {
            if path.parent() == Some(dir) {
                children.insert(path.clone(), entry.is_dir);
            }
        }
        children
            .into_iter()
            .filter(|(path, _)| self.is_live(path))
            .collect()
    }
}

#[allow(clippy::too_many_arguments)]
fn refresh_remove_subtree(
    view: &mut RefreshView<'_>,
    prefix: &Path,
    include_self: bool,
    dir_ids: &mut HashMap<u64, PathBuf>,
    path_to_frn: &mut HashMap<PathBuf, u64>,
    removed_dir_frns: &mut HashSet<u64>,
    upserted_dir_frns: &mut HashSet<u64>,
) {
    let mut doomed: HashSet<PathBuf> = view
        .index
        .subtree_paths(prefix, include_self)
        .into_iter()
        .filter(|path| view.is_live(path))
        .collect();
    for path in view.upserts.keys() {
        let matches = if include_self {
            path.starts_with(prefix)
        } else {
            path != prefix && path.starts_with(prefix)
        };
        if matches {
            doomed.insert(path.clone());
        }
    }
    for path in doomed {
        if let Some(frn) = path_to_frn.remove(&path) {
            dir_ids.remove(&frn);
            upserted_dir_frns.remove(&frn);
            removed_dir_frns.insert(frn);
        }
        view.remove(&path);
    }
}

/// Plans a refresh against `index` without mutating it. The returned outcome
/// carries the diff (`index` is left empty) and the truncation flag to apply.
///
/// The existing slots stay untouched except for entries whose directory
/// actually changed. This is the hot path used by background FSEvents / USN
/// refreshes, so it never clones the whole index or rebuilds all trigrams.
pub fn plan_authorized_dirs_refresh<L: DirLister>(
    index: &FileIndex,
    existing_dir_ids: &HashMap<u64, PathBuf>,
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
    changed_dirs: &[PathBuf],
    lister: &L,
) -> (RefreshOutcome, bool) {
    if roots.is_empty() || options.max_entries == 0 || changed_dirs.is_empty() {
        return (
            RefreshOutcome {
                dir_ids: existing_dir_ids.clone(),
                changed: false,
                ..RefreshOutcome::default()
            },
            index.is_truncated(),
        );
    }

    let mut canonical_roots = Vec::new();
    for root in roots.roots() {
        if has_parent_traversal(root) {
            continue;
        }
        let Ok(canonical_root) = std::fs::canonicalize(root) else {
            continue;
        };
        if &canonical_root == root && canonical_root.is_dir() {
            canonical_roots.push(canonical_root);
        }
    }
    if canonical_roots.is_empty() {
        return (
            RefreshOutcome {
                dir_ids: existing_dir_ids.clone(),
                changed: false,
                ..RefreshOutcome::default()
            },
            index.is_truncated(),
        );
    }

    let mut targets: Vec<(PathBuf, PathBuf, usize)> = Vec::new();
    let mut seen_targets: HashSet<PathBuf> = HashSet::new();
    for raw_dir in changed_dirs {
        let normalized = normalize(raw_dir.clone());
        let Some(owner) = canonical_roots
            .iter()
            .filter(|root| normalized.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())
        else {
            continue;
        };
        let Ok(rel) = normalized.strip_prefix(owner) else {
            continue;
        };
        let dir_depth = rel.components().count();
        if dir_depth >= options.max_depth {
            continue;
        }
        if seen_targets.insert(normalized.clone()) {
            targets.push((owner.clone(), normalized, dir_depth));
        }
    }
    if targets.is_empty() {
        return (
            RefreshOutcome {
                dir_ids: existing_dir_ids.clone(),
                changed: false,
                ..RefreshOutcome::default()
            },
            index.is_truncated(),
        );
    }
    targets.sort_by_key(|(_, dir, _)| dir.as_os_str().len());

    let mut view = RefreshView::new(index);
    let mut dir_ids = existing_dir_ids.clone();
    let mut path_to_frn: HashMap<PathBuf, u64> = dir_ids
        .iter()
        .map(|(&frn, path)| (path.clone(), frn))
        .collect();
    let mut removed_dir_frns: HashSet<u64> = HashSet::new();
    let mut upserted_dir_frns: HashSet<u64> = HashSet::new();
    let mut truncated = index.is_truncated();
    let mut rewalked_roots: Vec<PathBuf> = Vec::new();
    let mut new_subdirs: VecDeque<(PathBuf, PathBuf, usize, IgnoreRules)> = VecDeque::new();

    for root in &canonical_roots {
        if !path_to_frn.contains_key(root) {
            if let Some(frn) = lister.dir_file_id(root) {
                dir_ids.insert(frn, root.clone());
                path_to_frn.insert(root.clone(), frn);
                upserted_dir_frns.insert(frn);
                removed_dir_frns.remove(&frn);
            }
        }
    }

    for (canonical_root, dir, dir_depth) in targets {
        if rewalked_roots
            .iter()
            .any(|ancestor| dir.starts_with(ancestor))
        {
            continue;
        }
        let Some(raw_children) = lister.list_dir(&dir) else {
            let include_self = dir != canonical_root;
            refresh_remove_subtree(
                &mut view,
                &dir,
                include_self,
                &mut dir_ids,
                &mut path_to_frn,
                &mut removed_dir_frns,
                &mut upserted_dir_frns,
            );
            continue;
        };
        let has_ignore_file = raw_children
            .iter()
            .any(|child| !child.is_dir && child.name == IGNORE_FILE_NAME);
        let Some(dir_rules) = effective_dir_rules(&canonical_root, &dir, rules, has_ignore_file)
        else {
            let include_self = dir != canonical_root;
            refresh_remove_subtree(
                &mut view,
                &dir,
                include_self,
                &mut dir_ids,
                &mut path_to_frn,
                &mut removed_dir_frns,
                &mut upserted_dir_frns,
            );
            continue;
        };

        let mut sorted_children = raw_children;
        sorted_children.sort_by(|left, right| left.name.cmp(&right.name));

        let mut resolved_children: HashMap<PathBuf, ResolvedChild> = HashMap::new();
        for child in &sorted_children {
            if let Some((entry, dir_frn, should_recurse)) = resolve_child_entry(
                &canonical_root,
                &dir,
                child,
                dir_depth + 1,
                &dir_rules,
                options,
            ) {
                resolved_children.insert(entry.path.clone(), (entry, dir_frn, should_recurse));
            }
        }

        let existing_direct = view.direct_children(&dir);

        for (old_path, old_is_dir) in existing_direct {
            if !resolved_children.contains_key(&old_path) {
                if old_is_dir {
                    refresh_remove_subtree(
                        &mut view,
                        &old_path,
                        true,
                        &mut dir_ids,
                        &mut path_to_frn,
                        &mut removed_dir_frns,
                        &mut upserted_dir_frns,
                    );
                } else {
                    view.remove(&old_path);
                }
            }
        }

        let mut ordered_resolved: Vec<(PathBuf, ResolvedChild)> =
            resolved_children.into_iter().collect();
        ordered_resolved.sort_by(|left, right| left.0.cmp(&right.0));

        for (child_path, (new_entry, new_frn, should_recurse)) in ordered_resolved {
            let old_entry = view.lookup(&child_path);
            match old_entry {
                Some(old) if old.is_dir && new_entry.is_dir => {
                    let old_frn = path_to_frn.get(&child_path).copied();
                    let replaced_dir = matches!((old_frn, new_frn), (Some(a), Some(b)) if a != b);
                    if replaced_dir || has_ignore_file {
                        refresh_remove_subtree(
                            &mut view,
                            &child_path,
                            true,
                            &mut dir_ids,
                            &mut path_to_frn,
                            &mut removed_dir_frns,
                            &mut upserted_dir_frns,
                        );
                        if view.len() < options.max_entries {
                            view.touch(new_entry);
                            if let Some(frn) = new_frn {
                                dir_ids.insert(frn, child_path.clone());
                                path_to_frn.insert(child_path.clone(), frn);
                                removed_dir_frns.remove(&frn);
                                upserted_dir_frns.insert(frn);
                            }
                            if should_recurse && dir_depth + 1 < options.max_depth {
                                rewalked_roots.push(child_path.clone());
                                new_subdirs.push_back((
                                    canonical_root.clone(),
                                    child_path,
                                    dir_depth + 1,
                                    dir_rules.clone(),
                                ));
                            } else if should_recurse {
                                truncated = true;
                            }
                        } else {
                            truncated = true;
                        }
                    } else {
                        if old != new_entry {
                            view.touch(new_entry);
                        }
                        if let Some(frn) = new_frn {
                            if old_frn != Some(frn) {
                                dir_ids.insert(frn, child_path.clone());
                                path_to_frn.insert(child_path, frn);
                                removed_dir_frns.remove(&frn);
                                upserted_dir_frns.insert(frn);
                            }
                        }
                    }
                }
                Some(old) if !old.is_dir && !new_entry.is_dir => {
                    if old != new_entry {
                        view.touch(new_entry);
                    }
                }
                Some(old) => {
                    if old.is_dir {
                        refresh_remove_subtree(
                            &mut view,
                            &child_path,
                            true,
                            &mut dir_ids,
                            &mut path_to_frn,
                            &mut removed_dir_frns,
                            &mut upserted_dir_frns,
                        );
                    } else {
                        view.remove(&child_path);
                    }
                    if view.len() < options.max_entries {
                        view.touch(new_entry);
                        if let Some(frn) = new_frn {
                            dir_ids.insert(frn, child_path.clone());
                            path_to_frn.insert(child_path.clone(), frn);
                            removed_dir_frns.remove(&frn);
                            upserted_dir_frns.insert(frn);
                        }
                        if should_recurse && dir_depth + 1 < options.max_depth {
                            rewalked_roots.push(child_path.clone());
                            new_subdirs.push_back((
                                canonical_root.clone(),
                                child_path,
                                dir_depth + 1,
                                dir_rules.clone(),
                            ));
                        } else if should_recurse {
                            truncated = true;
                        }
                    } else {
                        truncated = true;
                    }
                }
                None => {
                    if view.len() >= options.max_entries {
                        truncated = true;
                        continue;
                    }
                    view.touch(new_entry);
                    if let Some(frn) = new_frn {
                        dir_ids.insert(frn, child_path.clone());
                        path_to_frn.insert(child_path.clone(), frn);
                        removed_dir_frns.remove(&frn);
                        upserted_dir_frns.insert(frn);
                    }
                    if should_recurse && dir_depth + 1 < options.max_depth {
                        rewalked_roots.push(child_path.clone());
                        new_subdirs.push_back((
                            canonical_root.clone(),
                            child_path,
                            dir_depth + 1,
                            dir_rules.clone(),
                        ));
                    } else if should_recurse {
                        truncated = true;
                    }
                }
            }
        }
    }

    while let Some((canonical_root, dir, depth, base_rules)) = new_subdirs.pop_front() {
        if view.len() >= options.max_entries {
            truncated = true;
            break;
        }
        if depth >= options.max_depth {
            truncated = true;
            continue;
        }
        let Some(mut children) = lister.list_dir(&dir) else {
            continue;
        };
        let has_ignore_file = children
            .iter()
            .any(|child| !child.is_dir && child.name == IGNORE_FILE_NAME);
        let dir_rules = if has_ignore_file {
            match load_flickignore(&dir, 1_000 + (depth as i32).saturating_mul(1_000)) {
                Some(extra) if !extra.is_empty() => base_rules.merged_with(&extra),
                _ => base_rules,
            }
        } else {
            base_rules
        };
        children.sort_by(|left, right| left.name.cmp(&right.name));
        for child in children {
            if view.len() >= options.max_entries {
                truncated = true;
                break;
            }
            let Some((entry, dir_frn, should_recurse)) = resolve_child_entry(
                &canonical_root,
                &dir,
                &child,
                depth + 1,
                &dir_rules,
                options,
            ) else {
                continue;
            };
            let entry_path = entry.path.clone();
            view.touch(entry);
            if let Some(frn) = dir_frn {
                dir_ids.insert(frn, entry_path.clone());
                path_to_frn.insert(entry_path.clone(), frn);
                removed_dir_frns.remove(&frn);
                upserted_dir_frns.insert(frn);
            }
            if should_recurse {
                if depth + 1 < options.max_depth {
                    new_subdirs.push_back((
                        canonical_root.clone(),
                        entry_path,
                        depth + 1,
                        dir_rules.clone(),
                    ));
                } else {
                    truncated = true;
                }
            }
        }
    }

    let changed = !view.removed.is_empty()
        || !view.upserted_paths.is_empty()
        || !removed_dir_frns.is_empty()
        || !upserted_dir_frns.is_empty();
    if !changed {
        return (
            RefreshOutcome {
                dir_ids,
                changed: false,
                ..RefreshOutcome::default()
            },
            truncated,
        );
    }

    let upserted_entries: Vec<FileEntry> = view
        .upserted_paths
        .iter()
        .filter_map(|path| view.upserts.get(path).cloned())
        .collect();
    let upserted_dir_ids: Vec<(u64, PathBuf)> = upserted_dir_frns
        .iter()
        .filter_map(|frn| dir_ids.get(frn).map(|path| (*frn, path.clone())))
        .collect();
    let removed_paths: Vec<PathBuf> = view.removed.into_iter().collect();

    (
        RefreshOutcome {
            index: FileIndex::default(),
            dir_ids,
            changed: true,
            removed_paths,
            upserted_entries,
            removed_dir_frns: removed_dir_frns.into_iter().collect(),
            upserted_dir_ids,
        },
        truncated,
    )
}

/// Applies a refresh directly to `index` in place and returns only the diff.
pub fn refresh_authorized_dirs_in_place<L: DirLister>(
    index: &mut FileIndex,
    existing_dir_ids: &HashMap<u64, PathBuf>,
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
    changed_dirs: &[PathBuf],
    lister: &L,
) -> RefreshOutcome {
    let (outcome, truncated) = plan_authorized_dirs_refresh(
        index,
        existing_dir_ids,
        roots,
        rules,
        options,
        changed_dirs,
        lister,
    );
    if outcome.changed {
        index.apply_incremental(&outcome.removed_paths, &outcome.upserted_entries, truncated);
    }
    outcome
}

/// Refresh wrapper that returns the resulting index (used by callers that own
/// an immutable snapshot). The hot background worker calls
/// [`refresh_authorized_dirs_in_place`] to avoid the clone.
pub fn refresh_authorized_dirs_with<L: DirLister>(
    existing: &FileIndex,
    existing_dir_ids: &HashMap<u64, PathBuf>,
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    options: &ScanOptions,
    changed_dirs: &[PathBuf],
    lister: &L,
) -> RefreshOutcome {
    let (mut outcome, truncated) = plan_authorized_dirs_refresh(
        existing,
        existing_dir_ids,
        roots,
        rules,
        options,
        changed_dirs,
        lister,
    );
    if outcome.changed {
        let mut index = existing.clone();
        index.apply_incremental(&outcome.removed_paths, &outcome.upserted_entries, truncated);
        outcome.index = index;
    } else {
        outcome.index = existing.clone();
    }
    outcome
}

/// Turns OS content-index hits into openable file rows. Native index results
/// can outlive permission changes, file removal, and folder ignore edits.
pub fn authorized_document_hits(
    roots: &AuthorizedRoots,
    rules: &IgnoreRules,
    paths: impl IntoIterator<Item = PathBuf>,
    cancelled: impl Fn() -> bool,
) -> Vec<FileEntry> {
    let mut seen = HashSet::new();
    let mut scopes: Vec<_> = roots
        .roots()
        .iter()
        .map(|root| (root, HashMap::new()))
        .collect();
    let mut result = Vec::new();
    for candidate in paths {
        if cancelled() {
            return Vec::new();
        }
        if !candidate.is_absolute() {
            continue;
        }
        let Ok(path) = roots.validate(&candidate) else {
            continue;
        };
        if !seen.insert(path.clone()) || path.to_str().is_none() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_hidden(name) {
            continue;
        }
        let Some(parent) = path.parent() else {
            continue;
        };
        let depth = scopes.iter_mut().find_map(|(root, cache)| {
            let relative = path.strip_prefix(root.as_path()).ok()?;
            let depth = relative.components().count();
            let rules = content_directory_rules(root, parent, rules, cache)?;
            (!rules.is_ignored(name, false)).then_some(depth)
        });
        let Some(depth) = depth else { continue };
        let Ok(metadata) = std::fs::metadata(&path) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|time| i64::try_from(time.as_secs()).ok());
        result.push(FileEntry {
            name: name.to_owned(),
            path,
            is_dir: false,
            size: Some(metadata.len()),
            modified,
            depth,
        });
    }
    result.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
    result
}

/// Rechecks small plain-text index hits against their current UTF-8 body.
/// Formats that require an importer, or files we cannot read in full, still
/// rely on the system index.
pub fn document_hit_matches_current_text(entry: &FileEntry, lowercase_query: &str) -> bool {
    let extension = entry.path.extension().and_then(|value| value.to_str());
    let plain_text = extension.is_some_and(|value| {
        [
            "txt", "md", "markdown", "rst", "log", "csv", "tsv", "rs", "js", "jsx", "ts", "tsx",
            "py", "swift", "go", "c", "h", "cpp", "java", "sh", "ps1", "json", "toml", "yaml",
            "yml",
        ]
        .contains(&value.to_ascii_lowercase().as_str())
    });
    if !plain_text
        || !entry
            .size
            .is_some_and(|size| size <= MAX_DOCUMENT_RECHECK_BYTES)
    {
        return true;
    }

    let Ok(file) = std::fs::File::open(&entry.path) else {
        return true;
    };
    let mut body = String::new();
    if file
        .take(MAX_DOCUMENT_RECHECK_BYTES + 1)
        .read_to_string(&mut body)
        .is_err()
        || body.len() as u64 > MAX_DOCUMENT_RECHECK_BYTES
        || body.contains('\0')
    {
        return true;
    }

    let body = body.to_lowercase();
    if lowercase_query.contains(' ') {
        let normalized = body.split_whitespace().collect::<Vec<_>>().join(" ");
        normalized.contains(lowercase_query)
    } else {
        body.contains(lowercase_query)
    }
}

fn content_directory_rules<'a>(
    root: &Path,
    dir: &Path,
    base: &IgnoreRules,
    cache: &'a mut HashMap<PathBuf, Option<IgnoreRules>>,
) -> Option<&'a IgnoreRules> {
    if !cache.contains_key(dir) {
        let relative = dir.strip_prefix(root).ok()?;
        let depth = i32::try_from(relative.components().count()).unwrap_or(i32::MAX);
        let inherited = if dir == root {
            Some(base)
        } else {
            let name = dir.file_name()?.to_str()?;
            content_directory_rules(root, dir.parent()?, base, cache).filter(|rules| {
                !is_hidden(name) && !is_opaque_bundle_dir(name) && !rules.is_ignored(name, true)
            })
        };
        let effective = inherited.map(|inherited| {
            let priority = 1_000i32.saturating_add(depth.saturating_mul(1_000));
            match load_flickignore(dir, priority) {
                Some(extra) if !extra.is_empty() => inherited.merged_with(&extra),
                _ => inherited.clone(),
            }
        });
        cache.insert(dir.to_path_buf(), effective);
    }
    cache.get(dir).and_then(Option::as_ref)
}

/// A whitelist of authorized directories.
///
/// Roots are canonicalized when registered so a symlink root pointing outside
/// is caught up front. Every candidate path is checked for `..` traversal
/// before resolution and checked against the canonicalized roots after
/// resolution, preventing symlink escapes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuthorizedRoots {
    roots: Vec<PathBuf>,
}

impl AuthorizedRoots {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the canonicalized roots in registration order.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Registers a directory as an authorized root.
    ///
    /// Rejects paths containing `..`, paths that cannot be resolved, and
    /// symlinks whose target differs from their own parent-resolved location
    /// (unless the target is already inside an existing authorized root).
    pub fn add_root(&mut self, root: impl AsRef<Path>) -> Result<PathBuf, RootError> {
        let root = root.as_ref();
        if has_parent_traversal(root) {
            return Err(RootError::Traversal);
        }
        let meta = std::fs::symlink_metadata(root).map_err(|error| RootError::Unresolvable {
            message: error.to_string(),
        })?;
        let canonical = std::fs::canonicalize(root).map_err(|error| RootError::Unresolvable {
            message: error.to_string(),
        })?;
        if meta.file_type().is_symlink() {
            let inside_existing = self
                .roots
                .iter()
                .any(|existing| canonical.starts_with(existing));
            if !inside_existing {
                return Err(RootError::SymlinkRoot {
                    path: root.to_path_buf(),
                });
            }
        }
        if !self.roots.contains(&canonical) {
            self.roots.push(canonical.clone());
        }
        Ok(canonical)
    }

    /// Adds an already-canonicalized root (useful for pure unit tests that do
    /// not touch the file system).
    pub fn add_canonical_root(&mut self, root: impl Into<PathBuf>) {
        let root = normalize(root.into());
        if !self.roots.contains(&root) {
            self.roots.push(root);
        }
    }

    /// Validates a candidate path against the whitelist on disk.
    ///
    /// Rejects `..` traversal before touching the filesystem, then resolves
    /// symlinks with `std::fs::canonicalize` and verifies the real path is
    /// inside one of the authorized roots.
    pub fn validate(&self, path: impl AsRef<Path>) -> Result<PathBuf, RootError> {
        if self.roots.is_empty() {
            return Err(RootError::NoRoots);
        }
        let path = path.as_ref();
        if has_parent_traversal(path) {
            return Err(RootError::Traversal);
        }
        let canonical = std::fs::canonicalize(path).map_err(|error| RootError::Unresolvable {
            message: error.to_string(),
        })?;
        if self.roots.iter().any(|root| canonical.starts_with(root)) {
            Ok(canonical)
        } else {
            Err(RootError::OutsideRoot { path: canonical })
        }
    }

    /// Pure lexical check without touching the filesystem. Rejects `..` and
    /// verifies the normalized path starts with one of the registered roots.
    pub fn validate_lexical(&self, path: impl AsRef<Path>) -> Result<PathBuf, RootError> {
        if self.roots.is_empty() {
            return Err(RootError::NoRoots);
        }
        let path = path.as_ref();
        if has_parent_traversal(path) {
            return Err(RootError::Traversal);
        }
        let normalized = normalize(path.to_path_buf());
        if self.roots.iter().any(|root| normalized.starts_with(root)) {
            Ok(normalized)
        } else {
            Err(RootError::OutsideRoot { path: normalized })
        }
    }
}

/// Whether a path tries to leave the directory it was given with `..`.
pub fn has_parent_traversal(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir))
}

/// Whether an ignore rule applies to files, directories, or both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnoreTarget {
    Both,
    FileOnly,
    DirOnly,
}

/// One ignore rule with a glob-like pattern over the entry name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoreRule {
    /// Glob-like pattern (`*` for any run of chars, `?` for one char),
    /// matched case-insensitively against the entry's basename.
    pub pattern: String,
    pub target: IgnoreTarget,
    /// Higher priority rules are evaluated first. Ties break by pattern text
    /// so evaluation order is always deterministic.
    pub priority: i32,
    /// When `true`, matching this rule *un-ignores* the entry (negation rule).
    pub negate: bool,
}

impl IgnoreRule {
    pub fn ignore(pattern: impl Into<String>, target: IgnoreTarget, priority: i32) -> Self {
        IgnoreRule {
            pattern: pattern.into(),
            target,
            priority,
            negate: false,
        }
    }

    pub fn allow(pattern: impl Into<String>, target: IgnoreTarget, priority: i32) -> Self {
        IgnoreRule {
            pattern: pattern.into(),
            target,
            priority,
            negate: true,
        }
    }

    pub fn matches(&self, name: &str, is_dir: bool) -> bool {
        let target_ok = match self.target {
            IgnoreTarget::Both => true,
            IgnoreTarget::FileOnly => !is_dir,
            IgnoreTarget::DirOnly => is_dir,
        };
        target_ok && name_glob_matches(&self.pattern, name)
    }
}

/// Deterministic ordered collection of [`IgnoreRule`]s.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoreRules {
    rules: Vec<IgnoreRule>,
}

impl IgnoreRules {
    pub fn new(mut rules: Vec<IgnoreRule>) -> Self {
        sort_ignore_rules(&mut rules);
        IgnoreRules { rules }
    }

    pub fn default_rules() -> Self {
        let mut rules: Vec<IgnoreRule> = IGNORED_DIRECTORY_NAMES
            .iter()
            .map(|name| IgnoreRule::ignore(*name, IgnoreTarget::DirOnly, 100))
            .collect();
        rules.push(IgnoreRule::ignore("*.tmp", IgnoreTarget::FileOnly, 50));
        rules.push(IgnoreRule::ignore("*.swp", IgnoreTarget::FileOnly, 50));
        rules.push(IgnoreRule::ignore(".DS_Store", IgnoreTarget::FileOnly, 50));
        IgnoreRules::new(rules)
    }

    pub fn add(&mut self, rule: IgnoreRule) {
        self.rules.push(rule);
        sort_ignore_rules(&mut self.rules);
    }

    pub fn merged_with(&self, extra: &[IgnoreRule]) -> Self {
        let mut combined = self.rules.clone();
        combined.extend(extra.iter().cloned());
        IgnoreRules::new(combined)
    }

    pub fn rules(&self) -> &[IgnoreRule] {
        &self.rules
    }

    /// Evaluates the rules in priority order (highest first, then pattern
    /// text). The first matching rule wins.
    pub fn is_ignored(&self, name: &str, is_dir: bool) -> bool {
        for rule in &self.rules {
            if rule.matches(name, is_dir) {
                return !rule.negate;
            }
        }
        false
    }
}

/// Parses `.flickignore` lines into ordered [`IgnoreRule`] values.
///
/// Supports blank lines, `#` comments, leading `!` negations, and trailing `/`
/// for directory-only rules. Later rules inside the same file receive slightly
/// higher priority so last-match-wins behaves like `.gitignore`.
pub fn parse_flickignore(content: &str, base_priority: i32) -> Vec<IgnoreRule> {
    let mut rules = Vec::new();
    for (idx, raw_line) in content.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (negate, rest) = match trimmed.strip_prefix('!') {
            Some(after) => (true, after.trim()),
            None => (false, trimmed),
        };
        if rest.is_empty() {
            continue;
        }
        let (target, pattern) = match rest.strip_suffix('/') {
            Some(dir_pat) => (IgnoreTarget::DirOnly, dir_pat.trim()),
            None => (IgnoreTarget::Both, rest),
        };
        if pattern.is_empty() {
            continue;
        }
        let priority = base_priority.saturating_add(idx.min(999) as i32);
        rules.push(if negate {
            IgnoreRule::allow(pattern, target, priority)
        } else {
            IgnoreRule::ignore(pattern, target, priority)
        });
    }
    rules
}

fn load_flickignore(dir: &Path, base_priority: i32) -> Option<Vec<IgnoreRule>> {
    let path = dir.join(IGNORE_FILE_NAME);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.file_type().is_file() || meta.len() > MAX_IGNORE_FILE_BYTES {
        return None;
    }
    let content = std::fs::read_to_string(&path).ok()?;
    Some(parse_flickignore(&content, base_priority))
}

fn sort_ignore_rules(rules: &mut [IgnoreRule]) {
    rules.sort_by(|left, right| {
        right
            .priority
            .cmp(&left.priority)
            .then_with(|| left.pattern.cmp(&right.pattern))
    });
}

fn name_glob_matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pattern_index, mut text_index) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_text = 0usize;
    while text_index < text.len() {
        let matched = match pattern.get(pattern_index) {
            Some('*') => false,
            Some('?') => true,
            Some(expected) => *expected == text[text_index],
            None => false,
        };
        if matched {
            pattern_index += 1;
            text_index += 1;
        } else if pattern.get(pattern_index) == Some(&'*') {
            star = Some(pattern_index);
            star_text = text_index;
            pattern_index += 1;
        } else if let Some(star_index) = star {
            pattern_index = star_index + 1;
            star_text += 1;
            text_index = star_text;
        } else {
            return false;
        }
    }
    while pattern.get(pattern_index) == Some(&'*') {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

/// One incremental change to apply to a [`FileIndex`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FileChange {
    Added(FileEntry),
    Modified(FileEntry),
    Deleted(PathBuf),
}

/// A file hit together with its match score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankedFile {
    pub entry: FileEntry,
    pub score: i32,
    pub exact: bool,
    /// Match positions inside the name, for highlighting.
    pub positions: Vec<usize>,
}

/// A hit while the search is still ranking, before the entry is copied out.
///
/// Ranking over thousands of entries copies nothing: only the index and the
/// score are carried around, and the entries of the winners are materialised
/// afterwards. Copying every match first is what pushes a long list past the
/// latency budget.
#[derive(Debug, Clone, Copy)]
struct Hit {
    index: usize,
    score: i32,
    depth: u32,
    exact: bool,
}

/// Sorts file hits: an exact name hit first, then the score, then the shallower
/// path, then the name. The path is the last tie-break so the order never
/// depends on the walk order.
pub fn sort_ranked(items: &mut [RankedFile]) {
    items.sort_by(|left, right| {
        right
            .exact
            .cmp(&left.exact)
            .then(right.score.cmp(&left.score))
            .then(left.entry.depth.cmp(&right.entry.depth))
            .then(
                left.entry
                    .name
                    .to_lowercase()
                    .cmp(&right.entry.name.to_lowercase()),
            )
            .then(left.entry.path.cmp(&right.entry.path))
    });
}

/// A cheap rejection test run before the full matcher.
///
/// `fuzzy::matches_prepared` builds three character buffers per entry, and on a
/// long list that allocation dominates. Most entries cannot match at all — the
/// query is not even a subsequence of the path — and that can be decided with
/// one pass over the bytes.
///
/// The test only applies when both sides are pure ASCII: folding full-width or
/// accented characters is the matcher's job, and repeating it here could reject
/// a real hit. In every other case nothing is decided and the matcher runs.
fn cannot_match(prepared: &[char], text: &str) -> bool {
    if prepared.is_empty() {
        return false;
    }
    if !prepared.iter().all(|value| value.is_ascii()) || !text.is_ascii() {
        return false;
    }
    let mut next = 0usize;
    for byte in text.as_bytes() {
        let character = *byte as char;
        if fuzzy::is_separator(character) {
            continue;
        }
        if character.to_ascii_lowercase() == prepared[next] {
            next += 1;
            if next == prepared.len() {
                return false;
            }
        }
    }
    true
}

const EMPTY_SIZE: u64 = u64::MAX;
const EMPTY_MODIFIED: i64 = i64::MIN;
#[derive(Debug, Clone, Copy)]
struct CompactEntry {
    path_start: u32,
    path_len: u32,
    name_start: u32,
    name_len: u32,
    key_start: u32,
    key_len: u32,
    size: u64,
    modified: i64,
    depth: u32,
    flags: u8,
    /// Two Bloom bits per folded path character. A query whose filter bits
    /// are not a subset of this value cannot be a subsequence of the path
    /// (and therefore neither of the name); collisions only cost time.
    char_filter: u64,
}

const FLAG_DIRECTORY: u8 = 0b0000_0001;
const FLAG_DELETED: u8 = 0b0000_0010;

impl CompactEntry {
    fn path<'a>(&self, arena: &'a str) -> &'a str {
        &arena[self.path_start as usize..(self.path_start + self.path_len) as usize]
    }

    fn name<'a>(&self, arena: &'a str) -> &'a str {
        &arena[self.name_start as usize..(self.name_start + self.name_len) as usize]
    }

    fn key<'a>(&self, arena: &'a str) -> &'a str {
        &arena[self.key_start as usize..(self.key_start + self.key_len) as usize]
    }

    fn is_dir(&self) -> bool {
        self.flags & FLAG_DIRECTORY != 0
    }

    fn is_deleted(&self) -> bool {
        self.flags & FLAG_DELETED != 0
    }
}

#[derive(Debug, Clone, Default)]
struct TrigramIndex {
    ranges: std::collections::HashMap<[char; 3], (u32, u32)>,
    postings: Vec<u8>,
}

impl TrigramIndex {
    fn from_postings(mut postings: std::collections::HashMap<[char; 3], Vec<u32>>) -> Self {
        let mut ranges = std::collections::HashMap::with_capacity(postings.len());
        let total: usize = postings.values().map(Vec::len).sum();
        let mut flat = Vec::with_capacity(total);
        for (gram, mut ids) in postings.drain() {
            let start = flat.len();
            let mut previous = 0u32;
            for (position, id) in ids.drain(..).enumerate() {
                let delta = if position == 0 { id } else { id - previous };
                push_varint(&mut flat, delta);
                previous = id;
            }
            let end = flat.len();
            let start = u32::try_from(start).expect("trigram posting offset exceeds u32");
            let end = u32::try_from(end).expect("trigram posting offset exceeds u32");
            ranges.insert(gram, (start, end));
        }
        flat.shrink_to_fit();
        Self {
            ranges,
            postings: flat,
        }
    }

    fn get(&self, key: &[char; 3]) -> Option<Vec<u32>> {
        let &(start, end) = self.ranges.get(key)?;
        let bytes = &self.postings[start as usize..end as usize];
        let mut cursor = 0usize;
        let mut previous = 0u32;
        let mut decoded = Vec::new();
        while cursor < bytes.len() {
            let delta = read_varint(bytes, &mut cursor)?;
            let id = previous.checked_add(delta)?;
            decoded.push(id);
            previous = id;
        }
        Some(decoded)
    }

    fn estimated_bytes(&self) -> usize {
        self.postings.capacity()
            + self.ranges.capacity()
                * (std::mem::size_of::<[char; 3]>() + std::mem::size_of::<(u32, u32)>() + 1)
    }
}

fn push_varint(output: &mut Vec<u8>, mut value: u32) {
    while value >= 0x80 {
        output.push((value as u8) | 0x80);
        value >>= 7;
    }
    output.push(value as u8);
}

fn read_varint(bytes: &[u8], cursor: &mut usize) -> Option<u32> {
    let mut value = 0u32;
    let mut shift = 0u32;
    loop {
        let byte = *bytes.get(*cursor)?;
        *cursor += 1;
        value |= u32::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 32 {
            return None;
        }
    }
}

/// A borrowed iterator over the entries stored in a [`FileIndex`].
pub struct FileEntries<'a> {
    index: &'a FileIndex,
    position: usize,
    remaining: usize,
}

impl Iterator for FileEntries<'_> {
    type Item = FileEntry;

    fn next(&mut self) -> Option<Self::Item> {
        while self.position < self.index.entries.len() {
            let slot = self.position;
            self.position += 1;
            if self.index.is_live(slot) {
                self.remaining = self.remaining.saturating_sub(1);
                return self.index.entry_at_slot(slot);
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl ExactSizeIterator for FileEntries<'_> {}

/// The searchable file list.
///
/// Entry strings live in one contiguous arena and the trigram postings in one
/// unit instead of one allocation per file or gram. Public results still carry
/// normal [`FileEntry`] values; only the resident index is compact.
#[derive(Debug, Clone, Default)]
pub struct FileIndex {
    entries: Vec<CompactEntry>,
    text: String,
    folded_names: String,
    /// Lowercase 3-char trigrams of each entry's path, pointing into one
    /// contiguous posting array. Sorted ascending document IDs.
    trigrams: TrigramIndex,
    /// Postings for slots appended since the last compaction. Slot IDs only
    /// grow, so every appended ID is larger than all IDs in `trigrams`.
    delta_trigrams: std::collections::HashMap<[char; 3], Vec<u32>>,
    /// Live slot ids ordered by path, enabling binary-search lookups and
    /// contiguous directory ranges without rebuilding the whole index. Built
    /// lazily so a fresh scan does not pay for an ordering only refreshes use.
    order: std::sync::OnceLock<Vec<u32>>,
    live: usize,
    truncated: bool,
}

impl PartialEq for FileIndex {
    fn eq(&self, other: &Self) -> bool {
        self.truncated == other.truncated && self.iter().eq(other.iter())
    }
}

impl Eq for FileIndex {}

impl FileIndex {
    pub fn new(entries: Vec<FileEntry>) -> Self {
        Self::with_truncated(entries, false)
    }

    pub fn with_truncated(entries: Vec<FileEntry>, truncated: bool) -> Self {
        let text_capacity = entries
            .iter()
            .map(|entry| entry.path.to_string_lossy().len() + entry.name.len())
            .sum();
        let folded_capacity = entries.iter().map(|entry| entry.name.len()).sum();
        let mut metas = Vec::with_capacity(entries.len());
        let mut text = String::with_capacity(text_capacity);
        let mut folded_names = String::with_capacity(folded_capacity);
        for entry in entries {
            let path = entry.path.to_string_lossy();
            let path_start = u32::try_from(text.len()).expect("file path arena exceeds 4 GiB");
            text.push_str(&path);
            let path_len = u32::try_from(path.len()).expect("individual file path exceeds 4 GiB");
            let name_start = u32::try_from(text.len()).expect("file path arena exceeds 4 GiB");
            text.push_str(&entry.name);
            let name_len =
                u32::try_from(entry.name.len()).expect("individual file name exceeds 4 GiB");
            let key_start =
                u32::try_from(folded_names.len()).expect("file name arena exceeds 4 GiB");
            let folded = entry.name.to_lowercase();
            folded_names.push_str(&folded);
            let key_len =
                u32::try_from(folded.len()).expect("individual folded file name exceeds 4 GiB");
            metas.push(CompactEntry {
                path_start,
                path_len,
                name_start,
                name_len,
                key_start,
                key_len,
                size: entry.size.unwrap_or(EMPTY_SIZE),
                modified: entry.modified.unwrap_or(EMPTY_MODIFIED),
                depth: entry.depth.min(u32::MAX as usize) as u32,
                flags: if entry.is_dir { FLAG_DIRECTORY } else { 0 },
                char_filter: path_name_char_filter(&path, &entry.name),
            });
        }
        let live = metas.len();
        let paths: Vec<&str> = metas.iter().map(|entry| entry.path(&text)).collect();
        let trigrams = TrigramIndex::from_postings(build_trigram_index(&paths));
        FileIndex {
            entries: metas,
            text,
            folded_names,
            trigrams,
            delta_trigrams: std::collections::HashMap::new(),
            order: std::sync::OnceLock::new(),
            live,
            truncated,
        }
    }

    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    /// Returns true if any live non-directory entry ends with the given file
    /// extension (with or without a leading dot, matched ASCII case-insensitively).
    pub fn has_file_extension(&self, extension: &str) -> bool {
        let trimmed = extension.trim_start_matches('.').to_ascii_lowercase();
        if trimmed.is_empty() {
            return false;
        }
        let suffix = format!(".{trimmed}");
        self.entries.iter().any(|entry| {
            !entry.is_deleted()
                && !entry.is_dir()
                && entry.key(&self.folded_names).ends_with(&suffix)
        })
    }

    pub fn iter(&self) -> FileEntries<'_> {
        FileEntries {
            index: self,
            position: 0,
            remaining: self.live,
        }
    }

    fn meta(&self, index: usize) -> Option<&CompactEntry> {
        self.entries.get(index)
    }

    fn is_live(&self, slot: usize) -> bool {
        self.entries
            .get(slot)
            .is_some_and(|entry| !entry.is_deleted())
    }

    fn path_at(&self, index: usize) -> &str {
        self.meta(index).expect("entry index").path(&self.text)
    }

    fn name_at(&self, index: usize) -> &str {
        self.meta(index).expect("entry index").name(&self.text)
    }

    pub fn entry_name(&self, index: usize) -> Option<&str> {
        let slot = self.nth_live_slot(index)?;
        self.meta(slot).map(|entry| entry.name(&self.text))
    }

    fn key_at(&self, index: usize) -> &str {
        self.meta(index)
            .expect("entry index")
            .key(&self.folded_names)
    }

    fn is_dir_at(&self, index: usize) -> bool {
        self.meta(index).expect("entry index").is_dir()
    }

    fn size_at(&self, index: usize) -> Option<u64> {
        match self.meta(index).expect("entry index").size {
            EMPTY_SIZE => None,
            value => Some(value),
        }
    }

    fn modified_at(&self, index: usize) -> Option<i64> {
        match self.meta(index).expect("entry index").modified {
            EMPTY_MODIFIED => None,
            value => Some(value),
        }
    }

    fn depth_at(&self, index: usize) -> usize {
        self.meta(index).expect("entry index").depth as usize
    }

    /// Materialises one entry. Callers that only rank or filter should use the
    /// borrowed accessors so an index scan does not allocate per candidate.
    pub fn entry_at(&self, index: usize) -> Option<FileEntry> {
        let slot = self.nth_live_slot(index)?;
        self.entry_at_slot(slot)
    }

    fn nth_live_slot(&self, ordinal: usize) -> Option<usize> {
        let mut seen = 0usize;
        for slot in 0..self.entries.len() {
            if !self.is_live(slot) {
                continue;
            }
            if seen == ordinal {
                return Some(slot);
            }
            seen += 1;
        }
        None
    }

    /// Materialises the entry at an internal index slot.
    ///
    /// Paged searches rank slots first and only call this for the rows of the
    /// page they return.
    pub fn entry_at_slot(&self, index: usize) -> Option<FileEntry> {
        let meta = self.meta(index)?;
        Some(FileEntry {
            name: meta.name(&self.text).to_string(),
            path: PathBuf::from(meta.path(&self.text)),
            is_dir: meta.is_dir(),
            size: self.size_at(index),
            modified: self.modified_at(index),
            depth: meta.depth as usize,
        })
    }

    pub fn find(&self, path: &Path) -> Option<FileEntry> {
        let slot = self.find_slot(path)?;
        self.entry_at_slot(slot)
    }

    fn find_slot(&self, path: &Path) -> Option<usize> {
        let normalized = normalize(path.to_path_buf());
        let needle = normalized.to_string_lossy();
        let order = self.order();
        let position = order
            .binary_search_by(|&slot| self.path_at(slot as usize).cmp(needle.as_ref()))
            .ok()?;
        Some(order[position] as usize)
    }

    fn order(&self) -> &[u32] {
        self.order.get_or_init(|| self.compute_order())
    }

    fn compute_order(&self) -> Vec<u32> {
        let mut order: Vec<u32> = (0..self.entries.len())
            .filter(|&slot| self.is_live(slot))
            .map(|slot| slot as u32)
            .collect();
        order.sort_unstable_by(|&left, &right| {
            self.path_at(left as usize)
                .cmp(self.path_at(right as usize))
        });
        order
    }

    fn ensure_order(&mut self) {
        if self.order.get().is_none() {
            let computed = self.compute_order();
            let _ = self.order.set(computed);
        }
    }

    /// The most recent entries first, for the empty query.
    pub fn recent(&self, limit: usize) -> Vec<FileEntry> {
        self.recent_matching(limit, |_, _, _| true)
    }

    pub fn recent_matching(
        &self,
        limit: usize,
        matches: impl Fn(&str, &str, bool) -> bool,
    ) -> Vec<FileEntry> {
        self.recent_matching_cancellable(limit, matches, || false)
    }

    /// The complete recent ordering as index slots, filtered before sorting.
    ///
    /// Paging keeps only these slot ids and materialises the rows of the page
    /// it returns. [`Self::recent_matching_cancellable`] remains the bounded
    /// preview path for small limits.
    pub fn recent_slots_cancellable<F: Fn() -> bool>(
        &self,
        matches: impl Fn(&str, &str, bool) -> bool,
        cancelled: F,
    ) -> Vec<u32> {
        if cancelled() {
            return Vec::new();
        }
        let mut candidates: Vec<(Option<i64>, u32)> = Vec::new();
        for index in 0..self.entries.len() {
            if index % 1024 == 0 && cancelled() {
                return Vec::new();
            }
            if self.is_live(index)
                && matches(
                    self.name_at(index),
                    self.path_at(index),
                    self.is_dir_at(index),
                )
            {
                candidates.push((self.modified_at(index), index as u32));
            }
        }
        candidates.sort_unstable_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| {
                    self.depth_at(left.1 as usize)
                        .cmp(&self.depth_at(right.1 as usize))
                })
                .then_with(|| {
                    self.key_at(left.1 as usize)
                        .cmp(self.key_at(right.1 as usize))
                })
                .then_with(|| left.1.cmp(&right.1))
        });
        candidates.into_iter().map(|(_, slot)| slot).collect()
    }

    pub fn recent_matching_cancellable<F: Fn() -> bool>(
        &self,
        limit: usize,
        matches: impl Fn(&str, &str, bool) -> bool,
        cancelled: F,
    ) -> Vec<FileEntry> {
        if limit == 0 {
            return Vec::new();
        }
        let mut candidates: Vec<(Option<i64>, usize)> = Vec::new();
        for index in 0..self.entries.len() {
            if index % 1024 == 0 && cancelled() {
                return Vec::new();
            }
            if self.is_live(index)
                && matches(
                    self.name_at(index),
                    self.path_at(index),
                    self.is_dir_at(index),
                )
            {
                candidates.push((self.modified_at(index), index));
            }
        }
        let compare = |left: &(Option<i64>, usize), right: &(Option<i64>, usize)| {
            right
                .0
                .cmp(&left.0)
                .then(self.depth_at(left.1).cmp(&self.depth_at(right.1)))
                .then_with(|| self.key_at(left.1).cmp(self.key_at(right.1)))
                // Slot order breaks ties the way the previous stable sort did.
                .then_with(|| left.1.cmp(&right.1))
        };
        if limit >= candidates.len() {
            candidates.sort_unstable_by(compare);
        } else if limit.saturating_mul(4) < candidates.len() {
            candidates.select_nth_unstable_by(limit, compare);
            candidates.truncate(limit);
            candidates.sort_unstable_by(compare);
        } else {
            candidates.sort_unstable_by(compare);
            candidates.truncate(limit);
        }
        let mut results = Vec::with_capacity(candidates.len());
        for (_, index) in candidates {
            if let Some(entry) = self.entry_at_slot(index) {
                results.push(entry);
            }
        }
        results
    }

    /// Applies a diff to the existing slots without cloning or rebuilding the
    /// untouched portion of the index. Removed and replaced slots become
    /// tombstones; new entries are appended and their trigrams are recorded in
    /// a delta layer until the next compaction.
    pub fn apply_incremental(
        &mut self,
        removed: &[PathBuf],
        upserted: &[FileEntry],
        truncated: bool,
    ) {
        self.ensure_order();
        for path in removed {
            self.remove_live_path(path);
        }
        for entry in upserted {
            self.upsert_entry(entry);
        }
        self.truncated = truncated;
        self.maybe_compact();
    }

    fn remove_live_path(&mut self, path: &Path) -> bool {
        let normalized = normalize(path.to_path_buf());
        let needle = normalized.to_string_lossy();
        let Ok(position) = self
            .order()
            .binary_search_by(|&slot| self.path_at(slot as usize).cmp(needle.as_ref()))
        else {
            return false;
        };
        let order = self.order.get_mut().expect("order initialized");
        let slot = order.remove(position) as usize;
        self.entries[slot].flags |= FLAG_DELETED;
        self.live -= 1;
        true
    }

    fn upsert_entry(&mut self, entry: &FileEntry) -> bool {
        let normalized = normalize(entry.path.clone());
        let needle = normalized.to_string_lossy();
        let existing = self
            .order()
            .binary_search_by(|&slot| self.path_at(slot as usize).cmp(needle.as_ref()));
        if let Ok(position) = existing {
            let slot = self.order()[position] as usize;
            if self.slot_matches(slot, entry, &needle) {
                return false;
            }
            self.order
                .get_mut()
                .expect("order initialized")
                .remove(position);
            self.entries[slot].flags |= FLAG_DELETED;
            self.live -= 1;
        }
        let slot = self.append_slot(entry, &needle);
        let insert_at = self
            .order()
            .binary_search_by(|&existing| self.path_at(existing as usize).cmp(needle.as_ref()))
            .unwrap_or_else(|position| position);
        self.order
            .get_mut()
            .expect("order initialized")
            .insert(insert_at, slot as u32);
        self.live += 1;
        true
    }

    fn slot_matches(&self, slot: usize, entry: &FileEntry, needle: &str) -> bool {
        let meta = &self.entries[slot];
        !meta.is_deleted()
            && meta.path(&self.text) == needle
            && meta.name(&self.text) == entry.name
            && meta.is_dir() == entry.is_dir
            && self.size_at(slot) == entry.size
            && self.modified_at(slot) == entry.modified
            && meta.depth as usize == entry.depth
    }

    fn append_slot(&mut self, entry: &FileEntry, path: &str) -> usize {
        let path_start = u32::try_from(self.text.len()).expect("file path arena exceeds 4 GiB");
        self.text.push_str(path);
        let path_len = u32::try_from(path.len()).expect("individual file path exceeds 4 GiB");
        let name_start = u32::try_from(self.text.len()).expect("file path arena exceeds 4 GiB");
        self.text.push_str(&entry.name);
        let name_len = u32::try_from(entry.name.len()).expect("individual file name exceeds 4 GiB");
        let key_start =
            u32::try_from(self.folded_names.len()).expect("file name arena exceeds 4 GiB");
        let folded = entry.name.to_lowercase();
        self.folded_names.push_str(&folded);
        let key_len =
            u32::try_from(folded.len()).expect("individual folded file name exceeds 4 GiB");
        self.entries.push(CompactEntry {
            path_start,
            path_len,
            name_start,
            name_len,
            key_start,
            key_len,
            size: entry.size.unwrap_or(EMPTY_SIZE),
            modified: entry.modified.unwrap_or(EMPTY_MODIFIED),
            depth: entry.depth.min(u32::MAX as usize) as u32,
            flags: if entry.is_dir { FLAG_DIRECTORY } else { 0 },
            char_filter: path_name_char_filter(path, &entry.name),
        });
        let slot = (self.entries.len() - 1) as u32;
        for gram in path_grams(path) {
            self.delta_trigrams.entry(gram).or_default().push(slot);
        }
        slot as usize
    }

    fn maybe_compact(&mut self) {
        let dead = self.entries.len().saturating_sub(self.live);
        if dead >= 2048 && dead * 4 >= self.entries.len() {
            self.compact();
        }
    }

    fn compact(&mut self) {
        let entries: Vec<FileEntry> = self.iter().collect();
        let truncated = self.truncated;
        *self = Self::with_truncated(entries, truncated);
    }

    /// Direct children of `dir` as `(path, is_dir)`, using the path-ordered
    /// slot list instead of scanning every entry.
    pub fn children_paths(&self, dir: &Path) -> Vec<(PathBuf, bool)> {
        let prefix = directory_prefix(dir);
        let mut out = Vec::new();
        let start = self.lower_bound(&prefix);
        let order = self.order();
        for &slot in &order[start..] {
            let path = self.path_at(slot as usize);
            if !path.starts_with(&prefix) {
                break;
            }
            let candidate = PathBuf::from(path);
            if candidate.parent() == Some(dir) {
                out.push((candidate, self.is_dir_at(slot as usize)));
            }
        }
        out
    }

    /// Every live entry at or below `prefix`.
    pub fn subtree_paths(&self, prefix: &Path, include_self: bool) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if include_self {
            if let Some(slot) = self.find_slot(prefix) {
                out.push(PathBuf::from(self.path_at(slot)));
            }
        }
        let dir_prefix = directory_prefix(prefix);
        let start = self.lower_bound(&dir_prefix);
        let order = self.order();
        for &slot in &order[start..] {
            let path = self.path_at(slot as usize);
            if !path.starts_with(&dir_prefix) {
                break;
            }
            out.push(PathBuf::from(path));
        }
        out
    }

    fn lower_bound(&self, prefix: &str) -> usize {
        self.order()
            .partition_point(|&slot| self.path_at(slot as usize) < prefix)
    }

    /// Applies a batch of incremental changes deterministically.
    ///
    /// `Added` and `Modified` replace any existing entry with the same
    /// normalized path; `Deleted` removes it. The resulting index is sorted by
    /// normalized path so the order never depends on the order changes arrived.
    pub fn apply_changes(&self, changes: &[FileChange]) -> FileIndex {
        let mut map: BTreeMap<PathBuf, FileEntry> = self
            .iter()
            .map(|entry| (normalize(entry.path.clone()), entry))
            .collect();
        for change in changes {
            match change {
                FileChange::Added(entry) | FileChange::Modified(entry) => {
                    let key = normalize(entry.path.clone());
                    let mut normalized_entry = entry.clone();
                    normalized_entry.path = key.clone();
                    map.insert(key, normalized_entry);
                }
                FileChange::Deleted(path) => {
                    map.remove(&normalize(path.clone()));
                }
            }
        }
        FileIndex::new(map.into_values().collect())
    }

    /// Matches the query against the name first and, when the name does not
    /// match, against the whole path. A name hit always wins: searching the
    /// path as well would only add cost and would let a deep file with a
    /// coincidental path outrank the file the user named.
    pub fn search(&self, query: &str, sensitivity: Sensitivity, limit: usize) -> Vec<RankedFile> {
        self.search_cancellable(query, sensitivity, limit, || false)
    }

    pub fn search_cancellable<F: Fn() -> bool>(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        limit: usize,
        cancelled: F,
    ) -> Vec<RankedFile> {
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        if limit == 0 {
            return Vec::new();
        }
        if cancelled() {
            return Vec::new();
        }
        // Fast path: intersect trigram postings for queries of length >= 3.
        let query_chars: Vec<char> = trimmed.to_lowercase().chars().collect();
        let query_filter = prepared_char_filter(&prepared);
        let total = self.len();
        // The full home file scope must include non-contiguous fuzzy matches,
        // even on large indexes where a bounded preview can use trigrams.
        if limit < total && query_chars.len() >= 3 {
            if let Some(candidates) = self.trigram_candidates(&query_chars) {
                let mut hits: Vec<Hit> = Vec::with_capacity(candidates.len().min(limit * 4));
                for (position, doc_id) in candidates.iter().enumerate() {
                    if position % 1024 == 0 && cancelled() {
                        return Vec::new();
                    }
                    let index = *doc_id as usize;
                    if (self.entries[index].char_filter & query_filter) != query_filter {
                        continue;
                    }
                    if let Some(hit) = self.score_entry(index, trimmed, &prepared, sensitivity) {
                        hits.push(hit);
                    }
                }
                if hits.len() >= limit || total > 50_000 {
                    select_top_hits(&mut hits, limit, self);
                    let mut results = Vec::with_capacity(hits.len());
                    for hit in hits {
                        if let Some(entry) = self.entry_at_slot(hit.index) {
                            results.push(RankedFile {
                                entry,
                                score: hit.score,
                                exact: hit.exact,
                                positions: self.highlight_positions(
                                    hit.index,
                                    &prepared,
                                    sensitivity,
                                ),
                            });
                        }
                    }
                    return results;
                }
            } else if total > 50_000 {
                return Vec::new();
            }
        }
        // Full scan fallback keeps fuzzy subsequence recall complete on
        // short queries and small/medium corpora.
        let mut hits: Vec<Hit> = Vec::new();
        for slot in 0..self.entries.len() {
            if slot % 1024 == 0 && cancelled() {
                return Vec::new();
            }
            if !self.is_live(slot) {
                continue;
            }
            if (self.entries[slot].char_filter & query_filter) != query_filter {
                continue;
            }
            if let Some(hit) = self.score_entry(slot, trimmed, &prepared, sensitivity) {
                hits.push(hit);
            }
        }
        select_top_hits(&mut hits, limit, self);
        let mut results = Vec::with_capacity(hits.len());
        for hit in hits {
            if let Some(entry) = self.entry_at_slot(hit.index) {
                results.push(RankedFile {
                    entry,
                    score: hit.score,
                    exact: hit.exact,
                    positions: self.highlight_positions(hit.index, &prepared, sensitivity),
                });
            }
        }
        results
    }

    /// Complete query ranking as index slots, with filtering before scoring.
    ///
    /// Unlike [`Self::search_cancellable`], this never takes the bounded
    /// trigram preview path: paging must keep the full fuzzy recall that the
    /// file page had when it requested `limit == len`.
    pub fn search_slots_cancellable<F: Fn() -> bool + Sync>(
        &self,
        query: &str,
        sensitivity: Sensitivity,
        matches: impl Fn(&str, &str, bool) -> bool + Sync,
        cancelled: F,
    ) -> Vec<u32> {
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        if cancelled() {
            return Vec::new();
        }
        let query_filter = prepared_char_filter(&prepared);
        let len = self.entries.len();
        let threads = if len >= 16_384 {
            std::thread::available_parallelism()
                .map(|count| count.get())
                .unwrap_or(1)
                .clamp(1, 8)
        } else {
            1
        };
        if threads <= 1 {
            let mut hits = self.scan_slot_range(
                0,
                len,
                trimmed,
                &prepared,
                sensitivity,
                query_filter,
                &matches,
                &cancelled,
            );
            if cancelled() {
                return Vec::new();
            }
            sort_hits(&mut hits, self);
            return hits.into_iter().map(|hit| hit.index as u32).collect();
        }
        let aborted = std::sync::atomic::AtomicBool::new(false);
        let chunk_size = len.div_ceil(threads);
        let mut chunks: Vec<Vec<Hit>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .filter_map(|thread_index| {
                    let start = thread_index * chunk_size;
                    if start >= len {
                        return None;
                    }
                    let end = (start + chunk_size).min(len);
                    let prepared_ref = &prepared;
                    let matches_ref = &matches;
                    let cancelled_ref = &cancelled;
                    let aborted_ref = &aborted;
                    Some(scope.spawn(move || {
                        let stop = || {
                            if aborted_ref.load(std::sync::atomic::Ordering::Relaxed) {
                                return true;
                            }
                            if cancelled_ref() {
                                aborted_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                                return true;
                            }
                            false
                        };
                        let mut local = self.scan_slot_range(
                            start,
                            end,
                            trimmed,
                            prepared_ref,
                            sensitivity,
                            query_filter,
                            matches_ref,
                            &stop,
                        );
                        if !aborted_ref.load(std::sync::atomic::Ordering::Relaxed) {
                            sort_hits(&mut local, self);
                        }
                        local
                    }))
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect()
        });
        if aborted.load(std::sync::atomic::Ordering::Acquire) || cancelled() {
            return Vec::new();
        }
        let hits = merge_sorted_hit_chunks(&mut chunks, self);
        hits.into_iter().map(|hit| hit.index as u32).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn scan_slot_range(
        &self,
        start: usize,
        end: usize,
        trimmed: &str,
        prepared: &[char],
        sensitivity: Sensitivity,
        query_filter: u64,
        matches: &(impl Fn(&str, &str, bool) -> bool + Sync),
        cancelled: &(impl Fn() -> bool + Sync),
    ) -> Vec<Hit> {
        let mut hits: Vec<Hit> = Vec::new();
        for slot in start..end {
            if (slot - start).is_multiple_of(1024) && cancelled() {
                return Vec::new();
            }
            if (self.entries[slot].char_filter & query_filter) != query_filter {
                continue;
            }
            if !self.is_live(slot) {
                continue;
            }
            if !matches(self.name_at(slot), self.path_at(slot), self.is_dir_at(slot)) {
                continue;
            }
            if let Some(hit) = self.score_entry(slot, trimmed, prepared, sensitivity) {
                hits.push(hit);
            }
        }
        hits
    }

    fn highlight_positions(
        &self,
        index: usize,
        prepared: &[char],
        sensitivity: Sensitivity,
    ) -> Vec<usize> {
        fuzzy::matches_prepared(prepared, self.name_at(index), sensitivity)
            .map(|matched| matched.positions)
            .unwrap_or_default()
    }

    fn score_entry(
        &self,
        index: usize,
        trimmed: &str,
        prepared: &[char],
        sensitivity: Sensitivity,
    ) -> Option<Hit> {
        if !self.is_live(index) {
            return None;
        }
        let name = self.name_at(index);
        let path_text = self.path_at(index);
        let matched = match fuzzy::matches_prepared_score(prepared, name, sensitivity) {
            Some(name) => Some(name),
            None => {
                if trimmed.is_empty() {
                    Some((0, false))
                } else if cannot_match(prepared, path_text) {
                    None
                } else {
                    fuzzy::matches_prepared_score(prepared, path_text, sensitivity)
                }
            }
        };
        let (score, exact) = matched?;
        Some(Hit {
            index,
            score,
            depth: self.entries[index].depth,
            exact,
        })
    }

    fn trigram_candidates(&self, query_chars: &[char]) -> Option<Vec<u32>> {
        if query_chars.len() < 3 {
            return None;
        }
        let mut lists: Vec<Vec<u32>> = Vec::with_capacity(query_chars.len() - 2);
        for window in query_chars.windows(3) {
            let key = [window[0], window[1], window[2]];
            lists.push(self.lookup_gram(&key)?);
        }
        lists.sort_by_key(|list| list.len());
        let mut acc = lists[0].to_vec();
        for list in &lists[1..] {
            if acc.is_empty() {
                break;
            }
            acc = intersect_sorted(&acc, list);
        }
        Some(acc)
    }

    fn lookup_gram(&self, key: &[char; 3]) -> Option<Vec<u32>> {
        match (self.trigrams.get(key), self.delta_trigrams.get(key)) {
            (None, None) => None,
            (Some(base), None) => Some(base),
            (None, Some(delta)) => Some(delta.clone()),
            (Some(mut base), Some(delta)) => {
                base.extend_from_slice(delta);
                Some(base)
            }
        }
    }

    /// Approximate resident heap footprint of the index, excluding allocator
    /// bookkeeping. Used by performance tests and diagnostics.
    pub fn estimated_memory_bytes(&self) -> usize {
        self.entries.capacity() * std::mem::size_of::<CompactEntry>()
            + self.text.capacity()
            + self.folded_names.capacity()
            + self.trigrams.estimated_bytes()
            + self
                .order
                .get()
                .map(|order| order.capacity() * std::mem::size_of::<u32>())
                .unwrap_or(0)
            + self.delta_trigrams.capacity()
                * (std::mem::size_of::<[char; 3]>() + std::mem::size_of::<Vec<u32>>() + 1)
            + self
                .delta_trigrams
                .values()
                .map(|ids| ids.capacity() * std::mem::size_of::<u32>())
                .sum::<usize>()
    }
}

const FILE_INDEX_SNAPSHOT_MAGIC: &[u8; 4] = b"FDIX";
const FILE_INDEX_SNAPSHOT_VERSION: u32 = 1;
const FILE_INDEX_SNAPSHOT_HEADER: usize = 32;
const COMPACT_ENTRY_SNAPSHOT_BYTES: usize = 53;
static FILE_INDEX_SNAPSHOT_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn snapshot_checksum(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn push_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn push_u64(output: &mut Vec<u8>, value: u64) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn push_i64(output: &mut Vec<u8>, value: i64) {
    output.extend_from_slice(&value.to_le_bytes());
}

/// Serializes the complete compact index, including tombstone/delta state, so
/// cold wake can avoid both SQLite row reconstruction and trigram rebuilding.
pub fn encode_index_snapshot(index: &FileIndex, generation: u64) -> Vec<u8> {
    let delta_items: usize = index
        .delta_trigrams
        .values()
        .map(|postings| postings.len() + 1)
        .sum();
    let capacity = FILE_INDEX_SNAPSHOT_HEADER
        + 32
        + index.entries.len() * COMPACT_ENTRY_SNAPSHOT_BYTES
        + index.text.len()
        + index.folded_names.len()
        + index.trigrams.ranges.len() * 20
        + index.trigrams.postings.len()
        + delta_items * 4
        + index.delta_trigrams.len() * 16;
    let mut output = Vec::with_capacity(capacity);
    output.resize(FILE_INDEX_SNAPSHOT_HEADER, 0);
    let payload_start = output.len();

    output.push(u8::from(index.truncated));
    push_u64(&mut output, index.live as u64);
    push_u64(&mut output, index.entries.len() as u64);
    for entry in &index.entries {
        push_u32(&mut output, entry.path_start);
        push_u32(&mut output, entry.path_len);
        push_u32(&mut output, entry.name_start);
        push_u32(&mut output, entry.name_len);
        push_u32(&mut output, entry.key_start);
        push_u32(&mut output, entry.key_len);
        push_u64(&mut output, entry.size);
        push_i64(&mut output, entry.modified);
        push_u32(&mut output, entry.depth);
        output.push(entry.flags);
        push_u64(&mut output, entry.char_filter);
    }
    push_u64(&mut output, index.text.len() as u64);
    output.extend_from_slice(index.text.as_bytes());
    push_u64(&mut output, index.folded_names.len() as u64);
    output.extend_from_slice(index.folded_names.as_bytes());

    push_u64(&mut output, index.trigrams.ranges.len() as u64);
    for (key, &(start, end)) in &index.trigrams.ranges {
        push_u32(&mut output, key[0] as u32);
        push_u32(&mut output, key[1] as u32);
        push_u32(&mut output, key[2] as u32);
        push_u32(&mut output, start);
        push_u32(&mut output, end);
    }
    push_u64(&mut output, index.trigrams.postings.len() as u64);
    output.extend_from_slice(&index.trigrams.postings);

    push_u64(&mut output, index.delta_trigrams.len() as u64);
    for (key, postings) in &index.delta_trigrams {
        push_u32(&mut output, key[0] as u32);
        push_u32(&mut output, key[1] as u32);
        push_u32(&mut output, key[2] as u32);
        push_u64(&mut output, postings.len() as u64);
        for &slot in postings {
            push_u32(&mut output, slot);
        }
    }

    let payload = &output[payload_start..];
    let checksum = snapshot_checksum(payload);
    let mut header = [0u8; FILE_INDEX_SNAPSHOT_HEADER];
    header[..4].copy_from_slice(FILE_INDEX_SNAPSHOT_MAGIC);
    header[4..8].copy_from_slice(&FILE_INDEX_SNAPSHOT_VERSION.to_le_bytes());
    header[8..16].copy_from_slice(&generation.to_le_bytes());
    header[16..24].copy_from_slice(&(payload.len() as u64).to_le_bytes());
    header[24..32].copy_from_slice(&checksum.to_le_bytes());
    output[..FILE_INDEX_SNAPSHOT_HEADER].copy_from_slice(&header);
    output
}

struct SnapshotReader<'a> {
    bytes: &'a [u8],
    cursor: usize,
}

impl<'a> SnapshotReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, cursor: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.cursor)
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let end = self.cursor.checked_add(length)?;
        let slice = self.bytes.get(self.cursor..end)?;
        self.cursor = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|bytes| bytes[0])
    }

    fn u32(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Option<u64> {
        let bytes: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(u64::from_le_bytes(bytes))
    }

    fn i64(&mut self) -> Option<i64> {
        let bytes: [u8; 8] = self.take(8)?.try_into().ok()?;
        Some(i64::from_le_bytes(bytes))
    }

    fn string(&mut self) -> Option<String> {
        let length = usize::try_from(self.u64()?).ok()?;
        let bytes = self.take(length)?;
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }
}

/// Restores a snapshot produced by [`encode_index_snapshot`].
pub fn decode_index_snapshot(bytes: &[u8]) -> Option<(FileIndex, u64)> {
    let header = bytes.get(..FILE_INDEX_SNAPSHOT_HEADER)?;
    if header.get(..4)? != FILE_INDEX_SNAPSHOT_MAGIC {
        return None;
    }
    let version = u32::from_le_bytes(header.get(4..8)?.try_into().ok()?);
    if version != FILE_INDEX_SNAPSHOT_VERSION {
        return None;
    }
    let generation = u64::from_le_bytes(header.get(8..16)?.try_into().ok()?);
    let payload_length =
        usize::try_from(u64::from_le_bytes(header.get(16..24)?.try_into().ok()?)).ok()?;
    let checksum = u64::from_le_bytes(header.get(24..32)?.try_into().ok()?);
    let payload = bytes.get(FILE_INDEX_SNAPSHOT_HEADER..)?;
    if payload.len() != payload_length || snapshot_checksum(payload) != checksum {
        return None;
    }

    let mut reader = SnapshotReader::new(payload);
    let truncated = match reader.u8()? {
        0 => false,
        1 => true,
        _ => return None,
    };
    let live = usize::try_from(reader.u64()?).ok()?;
    let entry_count = usize::try_from(reader.u64()?).ok()?;
    if entry_count > reader.remaining() / COMPACT_ENTRY_SNAPSHOT_BYTES {
        return None;
    }
    let mut entries = Vec::with_capacity(entry_count);
    for _ in 0..entry_count {
        let path_start = reader.u32()?;
        let path_len = reader.u32()?;
        let name_start = reader.u32()?;
        let name_len = reader.u32()?;
        let key_start = reader.u32()?;
        let key_len = reader.u32()?;
        let size = reader.u64()?;
        let modified = reader.i64()?;
        let depth = reader.u32()?;
        let flags = reader.u8()?;
        if flags & !(FLAG_DIRECTORY | FLAG_DELETED) != 0 {
            return None;
        }
        let char_filter = reader.u64()?;
        entries.push(CompactEntry {
            path_start,
            path_len,
            name_start,
            name_len,
            key_start,
            key_len,
            size,
            modified,
            depth,
            flags,
            char_filter,
        });
    }
    let text = reader.string()?;
    let folded_names = reader.string()?;
    let live_count = entries.iter().filter(|entry| !entry.is_deleted()).count();
    if live != live_count {
        return None;
    }
    for entry in &entries {
        for (start, length, arena) in [
            (entry.path_start, entry.path_len, text.as_str()),
            (entry.name_start, entry.name_len, text.as_str()),
            (entry.key_start, entry.key_len, folded_names.as_str()),
        ] {
            let start = usize::try_from(start).ok()?;
            let end = start.checked_add(usize::try_from(length).ok()?)?;
            if end > arena.len() || !arena.is_char_boundary(start) || !arena.is_char_boundary(end) {
                return None;
            }
        }
    }

    let range_count = usize::try_from(reader.u64()?).ok()?;
    if range_count > reader.remaining() / 20 {
        return None;
    }
    let mut ranges = HashMap::with_capacity(range_count);
    for _ in 0..range_count {
        let key = [
            char::from_u32(reader.u32()?)?,
            char::from_u32(reader.u32()?)?,
            char::from_u32(reader.u32()?)?,
        ];
        let start = reader.u32()?;
        let end = reader.u32()?;
        if start > end {
            return None;
        }
        ranges.insert(key, (start, end));
    }
    let postings_length = usize::try_from(reader.u64()?).ok()?;
    let postings = reader.take(postings_length)?.to_vec();
    if ranges
        .values()
        .any(|&(_, end)| end as usize > postings.len())
    {
        return None;
    }

    let delta_count = usize::try_from(reader.u64()?).ok()?;
    if delta_count > reader.remaining() / 16 {
        return None;
    }
    let mut delta_trigrams = HashMap::with_capacity(delta_count);
    for _ in 0..delta_count {
        let key = [
            char::from_u32(reader.u32()?)?,
            char::from_u32(reader.u32()?)?,
            char::from_u32(reader.u32()?)?,
        ];
        let count = usize::try_from(reader.u64()?).ok()?;
        if count > reader.remaining() / 4 {
            return None;
        }
        let mut postings = Vec::with_capacity(count);
        for _ in 0..count {
            let slot = reader.u32()? as usize;
            if slot >= entries.len() {
                return None;
            }
            postings.push(slot as u32);
        }
        delta_trigrams.insert(key, postings);
    }
    if reader.remaining() != 0 {
        return None;
    }

    Some((
        FileIndex {
            entries,
            text,
            folded_names,
            trigrams: TrigramIndex { ranges, postings },
            delta_trigrams,
            order: std::sync::OnceLock::new(),
            live,
            truncated,
        },
        generation,
    ))
}

/// Writes a binary snapshot through a same-directory temporary file so a
/// crash cannot expose a half-written cache to the next launch.
pub fn save_index_snapshot(path: &Path, index: &FileIndex, generation: u64) -> std::io::Result<()> {
    let _guard = FILE_INDEX_SNAPSHOT_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let bytes = encode_index_snapshot(index, generation);
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes)?;
    std::fs::rename(temp, path)
}

/// Loads a snapshot only when it belongs to the current SQLite generation.
pub fn load_index_snapshot(path: &Path, expected_generation: u64) -> Option<FileIndex> {
    let bytes = std::fs::read(path).ok()?;
    let (index, generation) = decode_index_snapshot(&bytes)?;
    (generation == expected_generation).then_some(index)
}

fn directory_prefix(dir: &Path) -> String {
    let mut prefix = dir.to_string_lossy().into_owned();
    if !prefix.ends_with(['/', '\\']) {
        prefix.push(std::path::MAIN_SEPARATOR);
    }
    prefix
}

fn path_grams(path_text: &str) -> Vec<[char; 3]> {
    let mut grams = Vec::new();
    collect_path_grams(path_text, &mut grams);
    grams
}

fn collect_path_grams(path_text: &str, grams: &mut Vec<[char; 3]>) {
    grams.clear();
    if path_text.is_ascii() {
        let bytes = path_text.as_bytes();
        if bytes.len() >= 3 {
            for window in bytes.windows(3) {
                grams.push([
                    window[0].to_ascii_lowercase() as char,
                    window[1].to_ascii_lowercase() as char,
                    window[2].to_ascii_lowercase() as char,
                ]);
            }
        }
    } else {
        let lowered = path_text.to_lowercase();
        let chars: Vec<char> = lowered.chars().collect();
        if chars.len() >= 3 {
            for window in chars.windows(3) {
                grams.push([window[0], window[1], window[2]]);
            }
        }
    }
    grams.sort_unstable();
    grams.dedup();
}

fn add_filter_bits(filter: &mut u64, folded: char) {
    let mut hash = folded as u32;
    hash ^= hash >> 16;
    hash = hash.wrapping_mul(0x7feb_352d);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x846c_a68b);
    hash ^= hash >> 16;
    *filter |= 1u64 << (hash & 63);
    *filter |= 1u64 << ((hash >> 6) & 63);
}

fn path_name_char_filter(path: &str, name: &str) -> u64 {
    let mut filter = 0u64;
    for raw in path.chars().chain(name.chars()) {
        let folded = fuzzy::fold(raw);
        if fuzzy::is_separator(folded) {
            continue;
        }
        add_filter_bits(&mut filter, folded);
    }
    filter
}

fn prepared_char_filter(prepared: &[char]) -> u64 {
    let mut filter = 0u64;
    for &folded in prepared {
        add_filter_bits(&mut filter, folded);
    }
    filter
}

fn build_trigram_index(paths: &[&str]) -> std::collections::HashMap<[char; 3], Vec<u32>> {
    const PARALLEL_THRESHOLD: usize = 4_096;
    let threads = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .clamp(1, 8);
    if threads <= 1 || paths.len() < PARALLEL_THRESHOLD {
        return build_trigram_index_range(paths, 0, paths.len());
    }
    let chunk_len = paths.len().div_ceil(threads);
    let chunk_maps = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for index in 0..threads {
            let start = index * chunk_len;
            if start >= paths.len() {
                break;
            }
            let end = (start + chunk_len).min(paths.len());
            handles.push(scope.spawn(move || build_trigram_index_range(paths, start, end)));
        }
        let mut maps = Vec::with_capacity(handles.len());
        for handle in handles {
            maps.push(handle.join().ok()?);
        }
        Some(maps)
    });
    let Some(chunk_maps) = chunk_maps else {
        return build_trigram_index_range(paths, 0, paths.len());
    };
    let mut merged: std::collections::HashMap<[char; 3], Vec<u32>> =
        std::collections::HashMap::new();
    for chunk in chunk_maps {
        for (gram, mut ids) in chunk {
            merged.entry(gram).or_default().append(&mut ids);
        }
    }
    merged
}

fn build_trigram_index_range(
    paths: &[&str],
    start: usize,
    end: usize,
) -> std::collections::HashMap<[char; 3], Vec<u32>> {
    let mut map: std::collections::HashMap<[char; 3], Vec<u32>> = std::collections::HashMap::new();
    let mut grams = Vec::new();
    for (offset, path_text) in paths[start..end].iter().enumerate() {
        let Ok(id) = u32::try_from(start + offset) else {
            break;
        };
        collect_path_grams(path_text, &mut grams);
        for &gram in &grams {
            map.entry(gram).or_default().push(id);
        }
    }
    map
}

fn intersect_sorted(left: &[u32], right: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(left.len().min(right.len()));
    let (mut i, mut j) = (0usize, 0usize);
    while i < left.len() && j < right.len() {
        match left[i].cmp(&right[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(left[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

/// Orders hits by the same rules as [`sort_ranked`], using the folded name of
/// the entry each hit points at.
///
/// `keys` holds the folded names: folding them here instead of inside the
/// comparison is what keeps sorting ten thousand hits cheap.
fn compare_hits(left: &Hit, right: &Hit, index: &FileIndex) -> std::cmp::Ordering {
    right
        .exact
        .cmp(&left.exact)
        .then(right.score.cmp(&left.score))
        .then(left.depth.cmp(&right.depth))
        .then_with(|| index.key_at(left.index).cmp(index.key_at(right.index)))
        .then_with(|| index.path_at(left.index).cmp(index.path_at(right.index)))
}

fn sort_hits(hits: &mut [Hit], index: &FileIndex) {
    hits.sort_unstable_by(|left, right| compare_hits(left, right, index));
}

fn merge_sorted_hit_chunks(chunks: &mut Vec<Vec<Hit>>, index: &FileIndex) -> Vec<Hit> {
    chunks.retain(|chunk| !chunk.is_empty());
    if chunks.is_empty() {
        return Vec::new();
    }
    if chunks.len() == 1 {
        return chunks.pop().unwrap_or_default();
    }
    while chunks.len() > 1 {
        let mut next = Vec::with_capacity(chunks.len().div_ceil(2));
        let mut iter = chunks.drain(..);
        while let Some(left) = iter.next() {
            let Some(right) = iter.next() else {
                next.push(left);
                break;
            };
            let mut merged = Vec::with_capacity(left.len() + right.len());
            let (mut left_index, mut right_index) = (0usize, 0usize);
            while left_index < left.len() && right_index < right.len() {
                if compare_hits(&left[left_index], &right[right_index], index)
                    != std::cmp::Ordering::Greater
                {
                    merged.push(left[left_index]);
                    left_index += 1;
                } else {
                    merged.push(right[right_index]);
                    right_index += 1;
                }
            }
            if left_index < left.len() {
                merged.extend_from_slice(&left[left_index..]);
            }
            if right_index < right.len() {
                merged.extend_from_slice(&right[right_index..]);
            }
            next.push(merged);
        }
        drop(iter);
        *chunks = next;
    }
    chunks.pop().unwrap_or_default()
}

/// Keeps and orders only the first `limit` hits, using linear-time selection
/// instead of fully sorting a large candidate set for a small preview.
fn select_top_hits(hits: &mut Vec<Hit>, limit: usize, index: &FileIndex) {
    if limit == 0 {
        hits.clear();
        return;
    }
    if hits.len() > limit {
        hits.select_nth_unstable_by(limit, |left, right| compare_hits(left, right, index));
        hits.truncate(limit);
    }
    sort_hits(hits, index);
}

#[cfg(test)]
mod tests {
    use super::*;

    static TIMING: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn listings() -> DirectoryListings {
        let mut listings = DirectoryListings::new();
        listings.insert(
            "/Users/tester/Project",
            vec![
                ListedChild::directory("flickdash", 100),
                ListedChild::directory("node_modules", 101),
                ListedChild::directory(".git", 102),
                ListedChild::file("notes.txt", 12, 103),
                ListedChild::file(".hidden", 3, 104),
            ],
        );
        listings.insert(
            "/Users/tester/Project/flickdash",
            vec![
                ListedChild::directory("src", 200),
                ListedChild::directory("target", 201),
                ListedChild::file("README.md", 40, 202),
            ],
        );
        listings.insert(
            "/Users/tester/Project/flickdash/src",
            vec![
                ListedChild::file("main.rs", 900, 300),
                ListedChild::file("lib.rs", 400, 301),
            ],
        );
        listings
    }

    fn names(index: &FileIndex) -> Vec<&str> {
        (0..index.len())
            .map(|position| index.entry_name(position).expect("entry"))
            .collect()
    }

    #[test]
    fn the_scan_walks_injected_listings_only() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project")]);
        let index = scan(&listings(), &options);
        // Depth 0: flickdash, notes.txt. Depth 1: src, README.md. Depth 2:
        // main.rs, lib.rs. node_modules, .git, target and .hidden are skipped.
        assert_eq!(
            names(&index),
            vec![
                "flickdash",
                "notes.txt",
                "README.md",
                "src",
                "lib.rs",
                "main.rs"
            ]
        );
        let main = index.find(Path::new("/Users/tester/Project/flickdash/src/main.rs"));
        assert_eq!(main.as_ref().map(|entry| entry.depth), Some(2));
        assert_eq!(main.as_ref().and_then(|entry| entry.size), Some(900));
        assert_eq!(main.as_ref().and_then(|entry| entry.modified), Some(300));
        assert!(index
            .find(Path::new("/Users/tester/Project/node_modules"))
            .is_none());
    }

    #[test]
    fn hidden_entries_can_be_included_and_the_depth_is_bounded() {
        let listings = listings();
        let mut options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project")]);
        options.include_hidden = true;
        let index = scan(&listings, &options);
        assert!(names(&index).contains(&".hidden"));
        assert!(
            !names(&index).contains(&".git"),
            "an ignored directory stays out even when hidden files are shown"
        );

        options.include_hidden = false;
        options.max_depth = 0;
        let shallow = scan(&listings, &options);
        assert_eq!(names(&shallow), vec!["flickdash", "notes.txt"]);

        options.max_depth = 1;
        let medium = scan(&listings, &options);
        assert_eq!(
            names(&medium),
            vec!["flickdash", "notes.txt", "README.md", "src"]
        );
    }

    #[test]
    fn the_entry_bound_is_respected() {
        let mut listings = DirectoryListings::new();
        let children: Vec<ListedChild> = (0..50)
            .map(|index| ListedChild::file(format!("file-{index}.txt"), 10, index))
            .collect();
        listings.insert("/data", children);
        let mut options = ScanOptions::with_roots(vec![PathBuf::from("/data")]);
        options.max_entries = 7;
        let index = scan(&listings, &options);
        assert_eq!(index.len(), 7);
    }

    #[test]
    fn a_directory_that_repeats_itself_is_walked_once() {
        let mut listings = DirectoryListings::new();
        listings.insert(
            "/loop",
            vec![
                ListedChild::directory("again", 1),
                ListedChild::file("top.txt", 1, 2),
            ],
        );
        // A symlink loop: the child points back at the root.
        listings.insert("/loop/again", vec![ListedChild::directory("loop", 3)]);
        listings.insert(
            "/loop/again/loop",
            vec![ListedChild::file("deep.txt", 1, 4)],
        );
        let options = ScanOptions::with_roots(vec![PathBuf::from("/loop")]);
        let index = scan(&listings, &options);
        assert_eq!(names(&index), vec!["again", "top.txt", "loop", "deep.txt"]);
    }

    #[test]
    fn a_hostile_listing_cannot_smuggle_a_path_in() {
        let mut listings = DirectoryListings::new();
        listings.insert(
            "/data",
            vec![
                ListedChild::file("../../etc/passwd", 1, 1),
                ListedChild::file("a/b", 1, 1),
                ListedChild::file("   ", 1, 1),
                ListedChild::file("fine.txt", 1, 1),
            ],
        );
        let options = ScanOptions::with_roots(vec![PathBuf::from("/data")]);
        let index = scan(&listings, &options);
        assert_eq!(names(&index), vec!["fine.txt"]);
    }

    #[test]
    fn unknown_roots_produce_an_empty_index() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/nowhere")]);
        assert!(scan(&listings(), &options).is_empty());
        assert!(scan(&DirectoryListings::new(), &ScanOptions::default()).is_empty());
    }

    #[test]
    fn a_trailing_separator_does_not_change_a_root() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project/")]);
        assert_eq!(scan(&listings(), &options).len(), 6);
        assert_eq!(normalize(PathBuf::from("/a/b/")), PathBuf::from("/a/b"));
        assert_eq!(normalize(PathBuf::from("/")), PathBuf::from("/"));
        assert_eq!(normalize(PathBuf::from("C:\\")), PathBuf::from("C:\\"));
        assert_eq!(
            normalize(PathBuf::from(r"\\?\C:\")),
            PathBuf::from(r"\\?\C:\")
        );
    }

    #[test]
    fn search_prefers_an_exact_name_hit() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project")]);
        let index = scan(&listings(), &options);
        let results = index.search("main.rs", Sensitivity::Medium, 10);
        assert_eq!(results[0].entry.name, "main.rs");
        assert!(results[0].exact);
        assert!(!results[0].positions.is_empty());

        let results = index.search("main", Sensitivity::Medium, 10);
        assert_eq!(results[0].entry.name, "main.rs");

        // The path is a fallback: "src main" does not match the name alone.
        let results = index.search("flickdashsrc", Sensitivity::Low, 10);
        assert!(!results.is_empty());
        assert!(results
            .iter()
            .any(|item| item.entry.path.to_string_lossy().contains("src")));

        assert!(index.search("zzzz", Sensitivity::Medium, 10).is_empty());
        assert_eq!(index.search("", Sensitivity::Medium, 3).len(), 3);
    }

    /// The cheap rejection test in front of the matcher only decides anything
    /// for pure ASCII. A non-ASCII path has to reach the real matcher, or a
    /// Chinese query would silently stop finding files.
    #[test]
    fn non_ascii_paths_are_matched_through_the_path_fallback() {
        let mut listings = DirectoryListings::new();
        listings.insert(
            "/Users/tester/文稿",
            vec![
                ListedChild::directory("项目", 1),
                ListedChild::file("readme.md", 10, 2),
            ],
        );
        listings.insert(
            "/Users/tester/文稿/项目",
            vec![ListedChild::file("设计稿.md", 20, 3)],
        );
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/文稿")]);
        let index = scan(&listings, &options);

        // The name itself matches.
        let results = index.search("设计稿", Sensitivity::Medium, 10);
        assert_eq!(results[0].entry.name, "设计稿.md");
        assert!(results[0].positions.len() == 3, "the name is highlighted");
        // The whole name only matches with the extension, which is what makes
        // an exact hit.
        assert!(index.search("设计稿.md", Sensitivity::Medium, 10)[0].exact);

        // The name does not match, so the path has to decide — and the path is
        // not ASCII.
        let results = index.search("文稿项目", Sensitivity::Medium, 10);
        assert!(
            !results.is_empty(),
            "a Chinese path has to reach the matcher"
        );
        assert!(results.iter().all(|item| item.positions.is_empty()));

        // Full-width input is folded to ASCII by the query preparation while
        // the path stays ASCII: the pair is mixed, so nothing may be rejected
        // early.
        let results = index.search("ｒｅａｄｍｅ", Sensitivity::Medium, 10);
        assert_eq!(results[0].entry.name, "readme.md");

        // And a query that cannot be a subsequence of anything is still
        // rejected without a match.
        assert!(index
            .search("文稿不存在", Sensitivity::Medium, 10)
            .is_empty());
        assert!(index.search("zzz", Sensitivity::Medium, 10).is_empty());
    }

    #[test]
    fn the_rejection_test_never_discards_a_real_hit() {
        // The filter only runs on pure ASCII pairs, and folding is left to the
        // matcher.
        assert!(cannot_match(&fuzzy::prepare_query("zzz"), "/a/b/main.rs"));
        assert!(!cannot_match(&fuzzy::prepare_query("main"), "/a/b/main.rs"));
        assert!(!cannot_match(&fuzzy::prepare_query(""), "/a/b/main.rs"));
        // One side non-ASCII: nothing is decided.
        assert!(!cannot_match(&fuzzy::prepare_query("设计"), "/a/设计.md"));
        assert!(!cannot_match(
            &fuzzy::prepare_query("main"),
            "/a/设计/main.md"
        ));
        // Full-width query folds to ASCII, the text does not: no early decision.
        assert!(!cannot_match(
            &fuzzy::prepare_query("ｍａｉｎ"),
            "/a/ＭＡＩＮ.md"
        ));
        // Separators in the path are skipped, as the matcher does.
        assert!(!cannot_match(&fuzzy::prepare_query("amrs"), "/a/b/main.rs"));
    }

    #[test]
    fn a_zero_limit_returns_nothing() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project")]);
        let index = scan(&listings(), &options);
        assert!(index.search("main", Sensitivity::Medium, 0).is_empty());
        assert!(index.search("", Sensitivity::Medium, 0).is_empty());
    }

    /// `search` ranks by index and only copies out the winners, so it does not
    /// go through the public [`sort_ranked`]. The two orders have to agree, or
    /// a caller sorting a list it built itself would see a different order than
    /// the panel does.
    #[test]
    fn the_public_sort_agrees_with_the_order_search_produces() {
        let entries: Vec<FileEntry> = (0..40)
            .map(|index| FileEntry {
                name: format!("report-{index}.md"),
                path: PathBuf::from(format!("/data/folder-{}/report-{index}.md", index % 5)),
                is_dir: false,
                size: Some(index),
                modified: Some(index as i64),
                depth: (index % 4) as usize,
            })
            .collect();
        let index = FileIndex::new(entries.clone());

        for query in ["report", "report-1", "data", "folder-3", ""] {
            let searched = index.search(query, Sensitivity::Low, 40);
            // The same hits, put through the public helper instead.
            let mut sorted = searched.clone();
            // Reversed first, so a helper that did nothing would still pass.
            sorted.reverse();
            sort_ranked(&mut sorted);
            assert_eq!(
                searched, sorted,
                "query {query:?}: sort_ranked disagrees with search"
            );
        }
    }

    #[test]
    fn a_shallower_hit_beats_a_deeper_one_at_the_same_score() {
        let mut listings = DirectoryListings::new();
        listings.insert("/root", vec![ListedChild::directory("deep", 1)]);
        listings.insert("/root/deep", vec![ListedChild::file("report.md", 1, 2)]);
        listings.insert("/other", vec![ListedChild::file("report.md", 1, 3)]);
        let options =
            ScanOptions::with_roots(vec![PathBuf::from("/root"), PathBuf::from("/other")]);
        let index = scan(&listings, &options);
        let results = index.search("report", Sensitivity::Medium, 10);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].entry.depth, 0);
        assert_eq!(results[0].entry.path, PathBuf::from("/other/report.md"));
    }

    #[test]
    fn recent_entries_come_first_on_an_empty_query() {
        let options = ScanOptions::with_roots(vec![PathBuf::from("/Users/tester/Project")]);
        let index = scan(&listings(), &options);
        let recent: Vec<String> = index
            .recent(3)
            .into_iter()
            .map(|entry| entry.name)
            .collect();
        assert_eq!(recent, vec!["lib.rs", "main.rs", "README.md"]);
        assert!(index.recent(0).is_empty());
    }

    #[test]
    fn compact_index_round_trips_absent_metadata_and_unicode_names() {
        let entries = vec![
            FileEntry {
                name: "Résumé 报告.MD".into(),
                path: PathBuf::from("/Users/tester/文稿/Résumé 报告.MD"),
                is_dir: false,
                size: None,
                modified: None,
                depth: 2,
            },
            FileEntry {
                name: "档案".into(),
                path: PathBuf::from("/Users/tester/文稿/档案"),
                is_dir: true,
                size: Some(0),
                modified: Some(42),
                depth: 1,
            },
        ];
        let index = FileIndex::new(entries.clone());

        assert_eq!(index.iter().collect::<Vec<_>>(), entries);
        assert_eq!(
            index.find(Path::new("/Users/tester/文稿/档案")),
            Some(entries[1].clone())
        );
        assert_eq!(index.recent(1), vec![entries[1].clone()]);
        assert!(index.estimated_memory_bytes() > 0);
    }

    #[test]
    fn paths_are_shortened_from_the_front_and_keep_the_tail() {
        let path = "/Users/jerry/Project/flickdash/src/main.rs";
        assert_eq!(shorten_path(path, 60), path);
        assert_eq!(shorten_path(path, path.chars().count()), path);
        assert_eq!(shorten_path(path, 24), "…/flickdash/src/main.rs");
        assert_eq!(shorten_path(path, 17), "…/src/main.rs");
        assert_eq!(shorten_path(path, 12), "…/main.rs");
        // The last segment still fits on its own at width 8, so no ellipsis is
        // needed; below that it is elided in the middle.
        assert_eq!(shorten_path(path, 8), "main.rs");
        assert_eq!(shorten_path(path, 6), "ma….rs");
        assert_eq!(shorten_path(path, 1), "…");
        assert_eq!(shorten_path(path, 0), "");
        for width in 1..40 {
            assert!(
                shorten_path(path, width).chars().count() <= width,
                "width {width} overflowed"
            );
        }
        // An absolute path keeps its leading separator when it all fits.
        assert_eq!(shorten_path("/Users/jerry", 40), "/Users/jerry");
        assert_eq!(shorten_path("/a/very/deep/tree", 12), "…/deep/tree");
    }

    #[test]
    fn windows_and_unc_paths_keep_their_separator() {
        let path = "C:\\Users\\tester\\Documents\\report.md";
        assert_eq!(shorten_path(path, 22), "…\\Documents\\report.md");
        assert_eq!(shorten_path(path, 12), "…\\report.md");
        let unc = "\\\\server\\share\\team\\file.txt";
        assert_eq!(shorten_path(unc, 16), "…\\team\\file.txt");
        assert_eq!(separator_of("C:\\a"), '\\');
        assert_eq!(separator_of("/a/b"), '/');
        assert_eq!(separator_of("mixed\\and/forward"), '/');
    }

    #[test]
    fn cjk_paths_are_counted_in_characters() {
        let path = "/Users/tester/文稿/项目/备忘录.md";
        assert_eq!(shorten_path(path, 12), "…/项目/备忘录.md");
        // Eight characters are exactly "…" plus the separator plus the last
        // segment, so the ellipsis still fits.
        assert_eq!(shorten_path(path, 8), "…/备忘录.md");
        assert_eq!(shorten_path(path, 7), "备忘录.md");
        assert!(shorten_path(path, 6).chars().count() <= 6);
        assert_eq!(elide_middle("备忘录内容测试", 5), "备忘…测试");
        assert_eq!(elide_middle("abc", 5), "abc");
        assert_eq!(elide_middle("abcdefgh", 5), "ab…gh");
        // Width 2 has room for the ellipsis and one character, and the tail is
        // the part that identifies a file.
        assert_eq!(elide_middle("abcdefgh", 2), "…h");
        assert_eq!(elide_middle("abcdefgh", 1), "…");
        assert_eq!(elide_middle("abcdefgh", 0), "");
    }

    #[test]
    fn the_subtitle_is_the_shortened_parent_path() {
        let entry = FileEntry {
            name: "main.rs".to_string(),
            path: PathBuf::from("/Users/tester/Project/flickdash/src/main.rs"),
            is_dir: false,
            size: Some(10),
            modified: Some(1),
            depth: 2,
        };
        assert_eq!(entry.subtitle(24), "…/Project/flickdash/src");
        assert_eq!(entry.subtitle(80), "/Users/tester/Project/flickdash/src");
        let root_entry = FileEntry {
            name: "main.rs".to_string(),
            path: PathBuf::from("main.rs"),
            is_dir: false,
            size: None,
            modified: None,
            depth: 0,
        };
        assert_eq!(root_entry.subtitle(24), "");
    }

    #[test]
    fn ignored_and_hidden_names_are_recognized() {
        for name in ["node_modules", "TARGET", ".git", "Library", "__pycache__"] {
            assert!(is_ignored_directory(name), "{name} should be ignored");
        }
        for name in ["src", "documents", "git"] {
            assert!(!is_ignored_directory(name));
        }
        assert!(is_hidden(".zshrc"));
        assert!(!is_hidden("zshrc"));
        assert!(!is_hidden(""));
    }

    #[test]
    fn entries_round_trip_through_serialization() {
        let entry = FileEntry {
            name: "备忘录.md".to_string(),
            path: PathBuf::from("/Users/tester/文稿/备忘录.md"),
            is_dir: false,
            size: Some(128),
            modified: Some(1_700_000_000),
            depth: 1,
        };
        let json = serde_json::to_string(&entry).expect("serialize");
        let restored: FileEntry = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored, entry);

        let child = ListedChild::file("a.txt", 1, 2);
        let json = serde_json::to_string(&child).expect("serialize");
        assert_eq!(
            serde_json::from_str::<ListedChild>(&json).expect("deserialize"),
            child
        );
    }

    /// The shipping budget for local matching is "10k entries P95 <= 20 ms".
    /// The file list is matched with the same scorer as the command list, so
    /// the same bound applies here.
    #[test]
    fn file_search_latency_over_ten_thousand_entries() {
        let _guard = TIMING.lock().unwrap_or_else(|error| error.into_inner());
        let entries: Vec<FileEntry> = (0..10_000)
            .map(|index| FileEntry {
                name: format!("document-{index}.md"),
                path: PathBuf::from(format!(
                    "/Users/tester/Project/folder-{}/document-{index}.md",
                    index % 50
                )),
                is_dir: false,
                size: Some(index as u64 * 32),
                modified: Some(1_700_000_000 + index as i64),
                depth: (index % 4) as usize,
            })
            .collect();
        let index = FileIndex::new(entries);
        let mut durations = Vec::new();
        for round in 0..30 {
            let query = format!("document-{}", (round * 7) % 1000);
            let started = std::time::Instant::now();
            let results = index.search(&query, Sensitivity::Medium, 50);
            durations.push(started.elapsed());
            assert!(!results.is_empty());
        }
        durations.sort();
        let median = durations[15];
        let p95 = durations[28];
        println!("file search, 10k entries: median {median:?}, p95 {p95:?}");
        let budget = if cfg!(debug_assertions) { 80 } else { 20 };
        assert!(
            p95 < std::time::Duration::from_millis(budget),
            "p95 too slow: {p95:?} (budget {budget} ms)"
        );
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;

    fn names(index: &FileIndex) -> Vec<&str> {
        (0..index.len())
            .map(|position| index.entry_name(position).expect("entry"))
            .collect()
    }

    fn entry(path: &str, name: &str, modified: i64) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            path: PathBuf::from(path),
            is_dir: false,
            size: Some(10),
            modified: Some(modified),
            depth: 1,
        }
    }

    #[test]
    fn authorized_roots_rejects_traversal_and_outside_paths() {
        let mut roots = AuthorizedRoots::new();
        assert_eq!(
            roots.validate_lexical("/allowed/a.txt"),
            Err(RootError::NoRoots)
        );
        roots.add_canonical_root("/allowed");
        assert_eq!(
            roots.validate_lexical("/allowed/../secret/a.txt"),
            Err(RootError::Traversal)
        );
        assert!(matches!(
            roots.validate_lexical("/other/a.txt"),
            Err(RootError::OutsideRoot { .. })
        ));
        assert_eq!(
            roots.validate_lexical("/allowed/sub/a.txt"),
            Ok(PathBuf::from("/allowed/sub/a.txt"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn authorized_roots_rejects_symlink_escape_and_symlink_root() {
        let temp = crate::fixture_dir();
        let base = std::fs::canonicalize(temp.path()).unwrap();
        let allowed = base.join("allowed");
        let outside = base.join("outside");
        std::fs::create_dir_all(&allowed).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let secret_file = outside.join("secret.txt");
        std::fs::write(&secret_file, b"synthetic").unwrap();
        let escape_link = allowed.join("escape.txt");
        std::os::unix::fs::symlink(&secret_file, &escape_link).unwrap();
        let symlink_root = base.join("symlink_root");
        std::os::unix::fs::symlink(&outside, &symlink_root).unwrap();

        let mut roots = AuthorizedRoots::new();
        assert!(matches!(
            roots.add_root(&symlink_root),
            Err(RootError::SymlinkRoot { .. })
        ));
        let canonical_allowed = roots.add_root(&allowed).unwrap();
        assert!(canonical_allowed.ends_with("allowed"));

        let good_file = allowed.join("ok.txt");
        std::fs::write(&good_file, b"ok").unwrap();
        assert!(roots.validate(&good_file).is_ok());
        assert!(matches!(
            roots.validate(&escape_link),
            Err(RootError::OutsideRoot { .. })
        ));
        assert_eq!(
            roots.validate(allowed.join("../outside/secret.txt")),
            Err(RootError::Traversal)
        );
    }

    #[test]
    fn ignore_rules_order_and_precedence() {
        let rules = IgnoreRules::new(vec![
            IgnoreRule::ignore("*.tmp", IgnoreTarget::FileOnly, 50),
            IgnoreRule::allow("keep.tmp", IgnoreTarget::FileOnly, 100),
            IgnoreRule::ignore("node_modules", IgnoreTarget::DirOnly, 100),
        ]);
        assert!(rules.is_ignored("scratch.tmp", false));
        assert!(!rules.is_ignored("scratch.tmp", true));
        assert!(!rules.is_ignored("keep.tmp", false));
        assert!(rules.is_ignored("node_modules", true));
        assert!(!rules.is_ignored("node_modules", false));
        assert!(!rules.is_ignored("README.md", false));

        let reversed = IgnoreRules::new(rules.rules().iter().rev().cloned().collect());
        assert_eq!(rules.rules(), reversed.rules());
    }

    #[test]
    fn scan_respects_custom_ignore_rules() {
        let mut listings = DirectoryListings::new();
        listings.insert(
            "/proj",
            vec![
                ListedChild::file("notes.md", 10, 1),
                ListedChild::file("cache.tmp", 5, 2),
                ListedChild::file("keep.tmp", 5, 3),
                ListedChild::directory("scratch", 4),
            ],
        );
        listings.insert("/proj/scratch", vec![ListedChild::file("inner.md", 1, 5)]);
        let mut options = ScanOptions::with_roots(vec![PathBuf::from("/proj")]);
        options.ignore_rules = Some(IgnoreRules::new(vec![
            IgnoreRule::ignore("*.tmp", IgnoreTarget::FileOnly, 50),
            IgnoreRule::allow("keep.tmp", IgnoreTarget::FileOnly, 100),
            IgnoreRule::ignore("scratch", IgnoreTarget::DirOnly, 50),
        ]));
        let index = scan(&listings, &options);
        assert_eq!(names(&index), vec!["keep.tmp", "notes.md"]);
    }

    #[test]
    fn apply_changes_merges_deterministically_and_removes_deleted() {
        let base = FileIndex::new(vec![
            entry("/root/a.txt", "a.txt", 1),
            entry("/root/b.txt", "b.txt", 2),
            entry("/root/stale.txt", "stale.txt", 3),
        ]);
        let changes = vec![
            FileChange::Added(entry("/root/c.txt", "c.txt", 4)),
            FileChange::Modified(entry("/root/b.txt", "b.txt", 20)),
            FileChange::Deleted(PathBuf::from("/root/stale.txt")),
        ];
        let merged = base.apply_changes(&changes);
        assert_eq!(names(&merged), vec!["a.txt", "b.txt", "c.txt"]);
        assert_eq!(
            merged
                .find(Path::new("/root/b.txt"))
                .and_then(|e| e.modified),
            Some(20)
        );
        assert!(merged.find(Path::new("/root/stale.txt")).is_none());
        assert!(merged.search("stale", Sensitivity::Medium, 10).is_empty());

        let mut reversed_changes = changes;
        reversed_changes.reverse();
        let merged_rev = base.apply_changes(&reversed_changes);
        assert_eq!(merged, merged_rev);
    }

    #[test]
    fn scan_authorized_dirs_respects_rules_limits_and_symlink_escape() {
        let temp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root_dir = temp.path().join("root");
        std::fs::create_dir_all(root_dir.join("docs")).unwrap();
        std::fs::create_dir_all(root_dir.join("node_modules/pkg")).unwrap();
        std::fs::write(root_dir.join("notes.md"), "hello").unwrap();
        std::fs::write(root_dir.join("docs/plan.txt"), "world").unwrap();
        std::fs::write(root_dir.join("node_modules/pkg/index.js"), "ignored").unwrap();
        std::fs::write(outside.path().join("secret.txt"), "nope").unwrap();

        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(
            outside.path().join("secret.txt"),
            root_dir.join("escape_link.txt"),
        );

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root_dir).unwrap();
        let rules = IgnoreRules::default_rules();
        let options = ScanOptions::with_roots(roots.roots().to_vec());

        let index = scan_authorized_dirs(&roots, &rules, &options);
        let names = names(&index);
        assert!(names.contains(&"notes.md"));
        assert!(names.contains(&"plan.txt"));
        assert!(!names.contains(&"node_modules"));
        assert!(!names.contains(&"index.js"));
        assert!(!names.contains(&"escape_link.txt"));
        assert!(!names.contains(&"secret.txt"));

        let source = root_dir.join("docs/source.rs");
        std::fs::write(&source, "fn sample() {}").unwrap();
        let documents = authorized_document_hits(
            &roots,
            &rules,
            [
                root_dir.join("docs/plan.txt"),
                source,
                root_dir.join("notes.md"),
                root_dir.join("notes.md"),
                root_dir.join("docs"),
                root_dir.join("node_modules/pkg/index.js"),
                root_dir.join("escape_link.txt"),
                root_dir.join("removed.txt"),
                outside.path().join("secret.txt"),
            ],
            || false,
        );
        let document_names: std::collections::BTreeSet<_> =
            documents.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(document_names, ["notes.md", "plan.txt", "source.rs"].into());
        assert_eq!(documents.len(), document_names.len());
        let current_matches = || {
            documents
                .iter()
                .filter(|entry| document_hit_matches_current_text(entry, "hello"))
                .map(|entry| entry.name.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(current_matches(), ["notes.md"]);
        std::fs::write(root_dir.join("notes.md"), "Hello again").unwrap();
        assert_eq!(current_matches(), ["notes.md"]);
        std::fs::write(root_dir.join("notes.md"), "Replaced since indexing").unwrap();
        assert!(current_matches().is_empty());

        let empty_roots = AuthorizedRoots::new();
        let empty = scan_authorized_dirs(&empty_roots, &rules, &options);
        assert!(empty.is_empty());
    }

    #[test]
    fn scan_respects_flickignore_and_truncation_flag() {
        let temp = tempfile::tempdir().unwrap();
        let root_dir = temp.path().join("root");
        std::fs::create_dir_all(root_dir.join("sub")).unwrap();
        std::fs::create_dir_all(root_dir.join("skipdir")).unwrap();
        std::fs::write(
            root_dir.join(".flickignore"),
            "# comment\n*.bak\nskipdir/\n!keep.bak\n",
        )
        .unwrap();
        std::fs::write(root_dir.join("a.bak"), "ignore").unwrap();
        std::fs::write(root_dir.join("keep.bak"), "keep").unwrap();
        std::fs::write(root_dir.join("sub/b.txt"), "ok").unwrap();
        std::fs::write(root_dir.join("skipdir/c.txt"), "ignore").unwrap();

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root_dir).unwrap();
        let rules = IgnoreRules::default_rules();
        let index = scan_authorized_dirs(
            &roots,
            &rules,
            &ScanOptions::with_roots(roots.roots().to_vec()),
        );
        let names = names(&index);
        assert!(
            names.contains(&"keep.bak"),
            "negation must keep keep.bak: {names:?}"
        );
        assert!(
            !names.contains(&"a.bak"),
            "*.bak must be ignored: {names:?}"
        );
        assert!(
            !names.contains(&"skipdir"),
            "skipdir/ must be ignored: {names:?}"
        );
        assert!(
            !names.contains(&"c.txt"),
            "children of skipdir/ must be ignored: {names:?}"
        );
        assert!(names.contains(&"b.txt"));
        assert!(!index.is_truncated());

        let documents = authorized_document_hits(
            &roots,
            &rules,
            [
                root_dir.join("a.bak"),
                root_dir.join("keep.bak"),
                root_dir.join("sub/b.txt"),
                root_dir.join("skipdir/c.txt"),
                root_dir.join(".flickignore"),
            ],
            || false,
        );
        let document_names: std::collections::BTreeSet<_> =
            documents.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(document_names, ["b.txt", "keep.bak"].into());

        let capped = scan_authorized_dirs(
            &roots,
            &rules,
            &ScanOptions {
                max_entries: 1,
                ..ScanOptions::with_roots(roots.roots().to_vec())
            },
        );
        assert_eq!(capped.len(), 1);
        assert!(capped.is_truncated());
    }

    #[test]
    fn resolve_direct_path_handles_file_dir_prefix_and_rejects_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("sample");
        std::fs::create_dir_all(&dir).unwrap();
        let file_a = dir.join("footer-icon.png");
        let file_b = dir.join("other.txt");
        std::fs::write(&file_a, "png").unwrap();
        std::fs::write(&file_b, "txt").unwrap();

        let mut roots = AuthorizedRoots::new();
        assert!(resolve_direct_path(file_a.to_str().unwrap(), 10, &roots)
            .unwrap()
            .is_empty());
        roots.add_root(&dir).unwrap();
        assert!(resolve_direct_path("footer", 10, &roots).is_none());
        assert!(resolve_direct_path("/tmp/../etc/passwd", 10, &roots).is_none());

        let exact = resolve_direct_path(file_a.to_str().unwrap(), 10, &roots).unwrap();
        assert_eq!(exact.len(), 1);
        assert_eq!(exact[0].name, "footer-icon.png");
        assert!(!exact[0].is_dir);

        let listed = resolve_direct_path(dir.to_str().unwrap(), 10, &roots).unwrap();
        let listed_names: Vec<&str> = listed.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(listed_names, vec!["footer-icon.png", "other.txt"]);

        let prefix_query = format!("{}/footer-", dir.to_string_lossy());
        let matched = resolve_direct_path(&prefix_query, 10, &roots).unwrap();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].name, "footer-icon.png");
    }

    #[test]
    fn incremental_refresh_updates_only_changed_dir_and_preserves_untouched_subtrees() {
        use std::cell::RefCell;

        struct CountingLister {
            listed: RefCell<Vec<PathBuf>>,
            frns: RefCell<HashMap<PathBuf, u64>>,
        }

        impl DirLister for CountingLister {
            fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>> {
                self.listed.borrow_mut().push(dir.to_path_buf());
                let mut entries = StdDirLister.list_dir(dir)?;
                let frns = self.frns.borrow();
                for entry in &mut entries {
                    if entry.is_dir {
                        entry.file_id = frns.get(&dir.join(&entry.name)).copied();
                    }
                }
                Some(entries)
            }

            fn dir_file_id(&self, dir: &Path) -> Option<u64> {
                self.frns.borrow().get(dir).copied()
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let keep_dir = root.join("keep");
        let drop_dir = root.join("drop");
        std::fs::create_dir_all(&keep_dir).unwrap();
        std::fs::create_dir_all(&drop_dir).unwrap();
        std::fs::write(keep_dir.join("deep.txt"), b"stay").unwrap();
        std::fs::write(drop_dir.join("old.txt"), b"bye").unwrap();
        std::fs::write(root.join("top.txt"), b"v1").unwrap();

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root).unwrap();
        let rules = IgnoreRules::default_rules();
        let options = ScanOptions::default();

        let mut frn_map = HashMap::new();
        frn_map.insert(root.clone(), 100);
        frn_map.insert(keep_dir.clone(), 101);
        frn_map.insert(drop_dir.clone(), 102);
        let lister = CountingLister {
            listed: RefCell::new(Vec::new()),
            frns: RefCell::new(frn_map),
        };

        let initial = scan_authorized_dirs_with(&roots, &rules, &options, &lister);
        assert_eq!(initial.dir_ids.get(&100), Some(&root));
        assert_eq!(initial.dir_ids.get(&101), Some(&keep_dir));
        assert_eq!(initial.dir_ids.get(&102), Some(&drop_dir));
        assert!(initial.index.find(&keep_dir.join("deep.txt")).is_some());
        assert!(initial.index.find(&drop_dir.join("old.txt")).is_some());

        // Mutate root: add a file, add a new nested subdir, delete `drop_dir`.
        std::fs::write(root.join("added.txt"), b"hello").unwrap();
        let brand_new = root.join("fresh");
        std::fs::create_dir_all(&brand_new).unwrap();
        std::fs::write(brand_new.join("nested.md"), b"new").unwrap();
        std::fs::remove_file(drop_dir.join("old.txt")).unwrap();
        std::fs::remove_dir(&drop_dir).unwrap();
        lister.frns.borrow_mut().insert(brand_new.clone(), 103);
        lister.listed.borrow_mut().clear();

        let outcome = refresh_authorized_dirs_with(
            &initial.index,
            &initial.dir_ids,
            &roots,
            &rules,
            &options,
            std::slice::from_ref(&root),
            &lister,
        );
        assert!(outcome.changed);
        // Untouched sibling directory `keep_dir` must NOT be re-listed.
        let listed = lister.listed.borrow();
        assert!(listed.contains(&root));
        assert!(listed.contains(&brand_new));
        assert!(!listed.contains(&keep_dir));
        drop(listed);

        assert!(outcome.index.find(&keep_dir.join("deep.txt")).is_some());
        assert!(outcome.index.find(&root.join("added.txt")).is_some());
        assert!(outcome.index.find(&brand_new.join("nested.md")).is_some());
        assert!(outcome.index.find(&drop_dir).is_none());
        assert!(outcome.index.find(&drop_dir.join("old.txt")).is_none());
        assert_eq!(outcome.dir_ids.get(&102), None);
        assert_eq!(outcome.dir_ids.get(&103), Some(&brand_new));
        assert!(outcome.removed_dir_frns.contains(&102));
        assert!(outcome.removed_paths.contains(&drop_dir.join("old.txt")));

        // Replacing `keep_dir` with a new FRN forces its subtree to be re-walked.
        std::fs::write(keep_dir.join("after-replace.txt"), b"fresh").unwrap();
        lister.frns.borrow_mut().insert(keep_dir.clone(), 201);
        lister.listed.borrow_mut().clear();
        let replaced = refresh_authorized_dirs_with(
            &outcome.index,
            &outcome.dir_ids,
            &roots,
            &rules,
            &options,
            std::slice::from_ref(&root),
            &lister,
        );
        assert!(replaced.changed);
        assert!(lister.listed.borrow().contains(&keep_dir));
        assert!(replaced
            .index
            .find(&keep_dir.join("after-replace.txt"))
            .is_some());
        assert_eq!(replaced.dir_ids.get(&101), None);
        assert_eq!(replaced.dir_ids.get(&201), Some(&keep_dir));
    }

    #[test]
    fn incremental_refresh_matches_full_rebuild_reference() {
        use std::cell::RefCell;

        struct TestLister {
            frns: RefCell<HashMap<PathBuf, u64>>,
        }

        impl DirLister for TestLister {
            fn list_dir(&self, dir: &Path) -> Option<Vec<NativeDirEntry>> {
                let mut entries = StdDirLister.list_dir(dir)?;
                let frns = self.frns.borrow();
                for entry in &mut entries {
                    if entry.is_dir {
                        entry.file_id = frns.get(&dir.join(&entry.name)).copied();
                    }
                }
                Some(entries)
            }

            fn dir_file_id(&self, dir: &Path) -> Option<u64> {
                self.frns.borrow().get(dir).copied()
            }
        }

        let temp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(temp.path()).unwrap();
        let alpha = root.join("alpha");
        let beta = root.join("beta");
        std::fs::create_dir_all(alpha.join("nested")).unwrap();
        std::fs::create_dir_all(&beta).unwrap();
        std::fs::write(alpha.join("one.txt"), b"one").unwrap();
        std::fs::write(alpha.join("nested/two.md"), b"two").unwrap();
        std::fs::write(beta.join("three.rs"), b"three").unwrap();
        std::fs::write(root.join("root.log"), b"log").unwrap();

        let mut roots = AuthorizedRoots::new();
        roots.add_root(&root).unwrap();
        let rules = IgnoreRules::default_rules();
        let options = ScanOptions::default();
        let mut frns = HashMap::new();
        frns.insert(root.clone(), 1);
        frns.insert(alpha.clone(), 2);
        frns.insert(alpha.join("nested"), 3);
        frns.insert(beta.clone(), 4);
        let lister = TestLister {
            frns: RefCell::new(frns),
        };

        let initial = scan_authorized_dirs_with(&roots, &rules, &options, &lister);
        let mut incremental = RefreshOutcome {
            index: initial.index,
            dir_ids: initial.dir_ids,
            ..RefreshOutcome::default()
        };
        let mut reference = incremental.clone();

        let assert_same = |new: &RefreshOutcome, old: &RefreshOutcome| {
            assert_eq!(new.changed, old.changed, "changed flag");
            assert_eq!(new.index.len(), old.index.len(), "live entry count");
            let mut new_entries: Vec<FileEntry> = new.index.iter().collect();
            let mut old_entries: Vec<FileEntry> = old.index.iter().collect();
            new_entries.sort_by(|a, b| a.path.cmp(&b.path));
            old_entries.sort_by(|a, b| a.path.cmp(&b.path));
            assert_eq!(new_entries, old_entries, "entry set");
            assert_eq!(new.dir_ids, old.dir_ids, "directory ids");
            let mut new_removed = new.removed_paths.clone();
            let mut old_removed = old.removed_paths.clone();
            new_removed.sort();
            old_removed.sort();
            assert_eq!(new_removed, old_removed, "removed paths");
            let mut new_upserted: Vec<PathBuf> = new
                .upserted_entries
                .iter()
                .map(|entry| entry.path.clone())
                .collect();
            let mut old_upserted: Vec<PathBuf> = old
                .upserted_entries
                .iter()
                .map(|entry| entry.path.clone())
                .collect();
            new_upserted.sort();
            old_upserted.sort();
            assert_eq!(new_upserted, old_upserted, "upserted paths");
            for query in [
                "one", "two", "three", "alpha", "fresh", "escaped", "deleted",
            ] {
                let new_hits: Vec<PathBuf> = new
                    .index
                    .search(query, Sensitivity::Medium, new.index.len())
                    .into_iter()
                    .map(|hit| hit.entry.path)
                    .collect();
                let old_hits: Vec<PathBuf> = old
                    .index
                    .search(query, Sensitivity::Medium, old.index.len())
                    .into_iter()
                    .map(|hit| hit.entry.path)
                    .collect();
                assert_eq!(new_hits, old_hits, "query {query}");
            }
        };

        let mut round = 0usize;
        let mut run_refresh = |changed: &Path| {
            round += 1;
            let next_incremental = {
                let mut index = incremental.index.clone();
                let delta = refresh_authorized_dirs_in_place(
                    &mut index,
                    &incremental.dir_ids,
                    &roots,
                    &rules,
                    &options,
                    std::slice::from_ref(&changed.to_path_buf()),
                    &lister,
                );
                RefreshOutcome { index, ..delta }
            };
            let next_reference = refresh_authorized_dirs_reference(
                &reference.index,
                &reference.dir_ids,
                &roots,
                &rules,
                &options,
                std::slice::from_ref(&changed.to_path_buf()),
                &lister,
            );
            assert_same(&next_incremental, &next_reference);
            incremental = next_incremental;
            reference = next_reference;
            let _ = round;
        };

        std::fs::write(alpha.join("one.txt"), b"one updated").unwrap();
        run_refresh(&alpha);

        std::fs::write(alpha.join("fresh.txt"), b"fresh").unwrap();
        std::fs::remove_file(alpha.join("nested/two.md")).unwrap();
        run_refresh(&alpha);

        std::fs::create_dir_all(alpha.join("escaped")).unwrap();
        std::fs::write(alpha.join("escaped/deep.txt"), b"deep").unwrap();
        std::fs::rename(beta.join("three.rs"), beta.join("deleted.rs.tmp")).unwrap();
        std::fs::write(beta.join("added.rs"), b"added").unwrap();
        run_refresh(&alpha);
        run_refresh(&beta);

        // Parent directory no longer lists the nested directory.
        std::fs::remove_file(alpha.join("escaped/deep.txt")).unwrap();
        std::fs::remove_dir(alpha.join("escaped")).unwrap();
        run_refresh(&alpha);

        // Ignore file appears: everything beneath alpha is re-evaluated.
        std::fs::write(alpha.join(".flickignore"), b"*.log\nignored/\n").unwrap();
        std::fs::create_dir_all(alpha.join("ignored")).unwrap();
        std::fs::write(alpha.join("ignored/hidden.txt"), b"skipped").unwrap();
        std::fs::write(alpha.join("kept.log"), b"log").unwrap();
        run_refresh(&alpha);

        // FRN replacement forces a subtree re-walk.
        lister.frns.borrow_mut().insert(alpha.clone(), 900);
        std::fs::write(alpha.join("after-replace.txt"), b"after").unwrap();
        run_refresh(&root);
    }

    #[test]
    fn incremental_updates_compact_once_tombstones_accumulate() {
        let entries: Vec<FileEntry> = (0..3_000)
            .map(|index| FileEntry {
                name: format!("file-{index:04}.txt"),
                path: PathBuf::from(format!("/virtual/file-{index:04}.txt")),
                is_dir: false,
                size: Some(index as u64),
                modified: Some(index as i64),
                depth: 1,
            })
            .collect();
        let mut index = FileIndex::new(entries.clone());
        let removed: Vec<PathBuf> = entries[..2_100]
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        let upserted: Vec<FileEntry> = (0..10)
            .map(|offset| FileEntry {
                name: format!("added-{offset:02}.md"),
                path: PathBuf::from(format!("/virtual/added-{offset:02}.md")),
                is_dir: false,
                size: Some(7),
                modified: Some(9_000 + offset as i64),
                depth: 1,
            })
            .collect();
        index.apply_incremental(&removed, &upserted, false);
        assert_eq!(index.len(), 910);
        assert!(index.find(Path::new("/virtual/file-0000.txt")).is_none());
        assert!(index.find(Path::new("/virtual/file-2999.txt")).is_some());
        for entry in &upserted {
            assert_eq!(index.find(&entry.path), Some(entry.clone()));
        }
        assert!(!index.is_truncated());
        let hits = index.search("added", Sensitivity::Medium, index.len());
        assert_eq!(hits.len(), 10);
        let hits = index.search("2999", Sensitivity::Medium, index.len());
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn file_index_snapshot_round_trips_state_and_rejects_damage() {
        let entries = vec![
            FileEntry {
                name: "report.pdf".into(),
                path: PathBuf::from("/virtual/docs/report.pdf"),
                is_dir: false,
                size: Some(42),
                modified: Some(1_700_000_000),
                depth: 2,
            },
            FileEntry {
                name: "设计稿.md".into(),
                path: PathBuf::from("/virtual/docs/设计稿.md"),
                is_dir: false,
                size: Some(9),
                modified: Some(1_700_000_001),
                depth: 2,
            },
            FileEntry {
                name: "removed.txt".into(),
                path: PathBuf::from("/virtual/docs/removed.txt"),
                is_dir: false,
                size: Some(1),
                modified: Some(1),
                depth: 2,
            },
        ];
        let mut index = FileIndex::with_truncated(entries, true);
        index.apply_incremental(
            &[PathBuf::from("/virtual/docs/removed.txt")],
            &[FileEntry {
                name: "added.md".into(),
                path: PathBuf::from("/virtual/docs/added.md"),
                is_dir: false,
                size: Some(7),
                modified: Some(1_700_000_010),
                depth: 2,
            }],
            true,
        );

        let encoded = encode_index_snapshot(&index, 42);
        let (decoded, generation) = decode_index_snapshot(&encoded).unwrap();
        assert_eq!(generation, 42);
        assert_eq!(decoded, index);
        assert!(decoded.is_truncated());
        assert_eq!(
            decoded.find(Path::new("/virtual/docs/added.md")),
            index.find(Path::new("/virtual/docs/added.md"))
        );
        for query in ["report", "设计", "added", "removed"] {
            assert_eq!(
                decoded.search(query, Sensitivity::Medium, decoded.len()),
                index.search(query, Sensitivity::Medium, index.len()),
                "query {query}"
            );
        }

        let mut corrupt = encoded.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0x01;
        assert!(decode_index_snapshot(&corrupt).is_none());
        assert!(decode_index_snapshot(&encoded[..12]).is_none());

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("file_index_snapshot.bin");
        save_index_snapshot(&path, &index, 42).unwrap();
        assert!(load_index_snapshot(&path, 42).is_some());
        assert!(load_index_snapshot(&path, 43).is_none());
    }

    #[test]
    fn search_and_recent_cancellation_stops_without_results() {
        let index = FileIndex::new(vec![FileEntry {
            name: "report.md".into(),
            path: PathBuf::from("/virtual/report.md"),
            is_dir: false,
            size: Some(1),
            modified: Some(1),
            depth: 1,
        }]);
        assert!(index
            .search_cancellable("report", Sensitivity::Medium, index.len(), || true)
            .is_empty());
        assert!(index
            .recent_matching_cancellable(index.len(), |_, _, _| true, || true)
            .is_empty());
    }

    #[test]
    fn slot_ranking_matches_full_search_and_recent_order_with_a_filter() {
        let index = FileIndex::new(vec![
            entry("/root/main.rs", "main.rs", 10),
            entry("/root/lib.rs", "lib.rs", 30),
            entry("/root/README.md", "README.md", 20),
            entry("/root/src/mod.rs", "mod.rs", 5),
        ]);
        let is_rust = |name: &str, _path: &str, is_dir: bool| {
            !is_dir && name.to_ascii_lowercase().ends_with(".rs")
        };
        for query in ["", "main", "rs", "flickdashsrc", "zzz"] {
            let expected: Vec<String> = if query.is_empty() {
                index
                    .recent_matching(index.len(), |name, path, is_dir| {
                        is_rust(name, path, is_dir)
                    })
                    .into_iter()
                    .map(|entry| entry.path.to_string_lossy().into_owned())
                    .collect()
            } else {
                index
                    .search(query, Sensitivity::Medium, index.len())
                    .into_iter()
                    .filter(|hit| is_rust(&hit.entry.name, "", hit.entry.is_dir))
                    .map(|hit| hit.entry.path.to_string_lossy().into_owned())
                    .collect()
            };
            let slots = if query.is_empty() {
                index.recent_slots_cancellable(
                    |name, path, is_dir| is_rust(name, path, is_dir),
                    || false,
                )
            } else {
                index.search_slots_cancellable(
                    query,
                    Sensitivity::Medium,
                    |name, path, is_dir| is_rust(name, path, is_dir),
                    || false,
                )
            };
            let actual: Vec<String> = slots
                .into_iter()
                .filter_map(|slot| index.entry_at_slot(slot as usize))
                .map(|entry| entry.path.to_string_lossy().into_owned())
                .collect();
            assert_eq!(actual, expected, "query {query:?}");
        }
    }

    #[test]
    fn slot_ranking_keeps_non_contiguous_fuzzy_hits() {
        let index = FileIndex::new(vec![
            entry("/root/a1b2c3.txt", "a1b2c3.txt", 2),
            entry("/root/abc.txt", "abc.txt", 1),
            entry("/root/unrelated.md", "unrelated.md", 3),
        ]);
        let slots =
            index.search_slots_cancellable("abc", Sensitivity::Medium, |_, _, _| true, || false);
        let names: Vec<String> = slots
            .into_iter()
            .filter_map(|slot| index.entry_at_slot(slot as usize))
            .map(|entry| entry.name)
            .collect();
        assert!(names.contains(&"abc.txt".to_string()));
        assert!(names.contains(&"a1b2c3.txt".to_string()));
        assert!(!names.contains(&"unrelated.md".to_string()));
    }

    #[test]
    fn slot_ranking_stops_when_cancelled() {
        let index = FileIndex::new(vec![
            entry("/root/main.rs", "main.rs", 10),
            entry("/root/lib.rs", "lib.rs", 20),
        ]);
        assert!(index
            .search_slots_cancellable("main", Sensitivity::Medium, |_, _, _| true, || true)
            .is_empty());
        assert!(index
            .recent_slots_cancellable(|_, _, _| true, || true)
            .is_empty());
    }

    #[test]
    fn parallel_slot_ranking_matches_single_pass_search() {
        let entries: Vec<FileEntry> = (0..18_000)
            .map(|entry_index| FileEntry {
                name: format!(
                    "file-{}-{entry_index:05}.txt",
                    if entry_index % 3 == 0 {
                        "alpha"
                    } else {
                        "beta"
                    }
                ),
                path: PathBuf::from(format!(
                    "/root/g{}/file-{entry_index:05}.txt",
                    entry_index % 10
                )),
                is_dir: false,
                size: Some(entry_index as u64),
                modified: Some(1_000 + entry_index as i64),
                depth: 2 + (entry_index % 3),
            })
            .collect();
        let index = FileIndex::new(entries);
        let expected: Vec<u32> = index
            .search("a", Sensitivity::Medium, index.len())
            .into_iter()
            .map(|hit| index.find_slot(&hit.entry.path).unwrap() as u32)
            .collect();
        let actual =
            index.search_slots_cancellable("a", Sensitivity::Medium, |_, _, _| true, || false);
        assert_eq!(actual, expected);
        assert!(index
            .search_slots_cancellable("a", Sensitivity::Medium, |_, _, _| true, || true)
            .is_empty());
    }

    #[test]
    fn file_entries_exact_size_stays_accurate_across_tombstones() {
        let mut index = FileIndex::new(vec![
            entry("/root/a.txt", "a.txt", 1),
            entry("/root/b.txt", "b.txt", 2),
            entry("/root/c.txt", "c.txt", 3),
            entry("/root/d.txt", "d.txt", 4),
        ]);
        index.apply_incremental(
            &[PathBuf::from("/root/a.txt"), PathBuf::from("/root/b.txt")],
            &[entry("/root/e.txt", "e.txt", 5)],
            false,
        );
        assert_eq!(index.len(), 3);
        let mut iter = index.iter();
        assert_eq!(iter.len(), 3);
        assert_eq!(iter.size_hint(), (3, Some(3)));
        let first = iter.next().unwrap();
        assert_eq!(first.name, "c.txt");
        assert_eq!(iter.len(), 2);
        assert_eq!(iter.size_hint(), (2, Some(2)));
        let second = iter.next().unwrap();
        assert_eq!(second.name, "d.txt");
        assert_eq!(iter.len(), 1);
        assert_eq!(iter.size_hint(), (1, Some(1)));
        let third = iter.next().unwrap();
        assert_eq!(third.name, "e.txt");
        assert_eq!(iter.len(), 0);
        assert_eq!(iter.size_hint(), (0, Some(0)));
        assert!(iter.next().is_none());
    }

    #[test]
    fn detects_live_file_extensions_ignoring_directories_and_tombstones() {
        let mut dir_named_pdf = entry("/root/folder.pdf", "folder.pdf", 1);
        dir_named_pdf.is_dir = true;
        let mut index = FileIndex::new(vec![
            dir_named_pdf,
            entry("/root/notes.txt", "notes.txt", 2),
        ]);
        assert!(!index.has_file_extension("pdf"));
        assert!(index.has_file_extension(".TXT"));

        index.apply_incremental(&[], &[entry("/root/Report.PDF", "Report.PDF", 3)], false);
        assert!(index.has_file_extension("pdf"));
        assert!(index.has_file_extension(".pdf"));

        index.apply_incremental(&[PathBuf::from("/root/Report.PDF")], &[], false);
        assert!(!index.has_file_extension("pdf"));
    }

    #[test]
    fn display_path_strips_windows_verbatim_prefixes_only() {
        assert_eq!(
            display_path(r"\\?\D:\Docs\report.pdf"),
            r"D:\Docs\report.pdf"
        );
        assert_eq!(
            display_path(r"\\?\UNC\server\share\team\plan.md"),
            r"\\server\share\team\plan.md"
        );
        assert_eq!(
            display_path(r"\\?\unc\server\share\team\plan.md"),
            r"\\server\share\team\plan.md"
        );
        assert_eq!(display_path(r"D:\Docs\report.pdf"), r"D:\Docs\report.pdf");
        assert_eq!(
            display_path(r"\\server\share\a.txt"),
            r"\\server\share\a.txt"
        );
        assert_eq!(display_path("/Users/jerry/a.txt"), "/Users/jerry/a.txt");
        #[cfg(target_os = "windows")]
        {
            let entry = entry(r"\\?\D:\Docs\Projects\report.pdf", "report.pdf", 1);
            assert!(!entry.subtitle(40).starts_with(r"\\?\"));
            assert_eq!(entry.subtitle(40), r"D:\Docs\Projects");
        }
    }
}
