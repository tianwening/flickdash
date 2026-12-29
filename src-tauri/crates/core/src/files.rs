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

use crate::fuzzy::{self, MatchScore, Sensitivity};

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
        shorten_path(&parent, max_width)
    }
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
    if roots.is_empty() || options.max_entries == 0 {
        return FileIndex::default();
    }
    let mut entries = Vec::new();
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
        let dir_rules = match load_flickignore(&dir, 1_000 + (depth as i32).saturating_mul(1_000)) {
            Some(extra) if !extra.is_empty() => base_rules.merged_with(&extra),
            _ => base_rules,
        };
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<_> = read_dir.flatten().collect();
        children.sort_by_key(|entry| entry.file_name());
        for child in children {
            if entries.len() >= options.max_entries {
                truncated = true;
                break;
            }
            let path = child.path();
            if has_parent_traversal(&path) {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let is_symlink = meta.file_type().is_symlink();
            let canonical_path = match std::fs::canonicalize(&path) {
                Ok(target) if target.starts_with(&canonical_root) => target,
                _ => continue,
            };
            let name = child.file_name().to_string_lossy().to_string();
            if !options.include_hidden && is_hidden(&name) {
                continue;
            }
            let is_dir = canonical_path.is_dir();
            if dir_rules.is_ignored(&name, is_dir) {
                continue;
            }
            let entry_meta = if is_symlink {
                std::fs::metadata(&canonical_path).ok()
            } else {
                Some(meta)
            };
            let size = entry_meta.as_ref().filter(|m| !m.is_dir()).map(|m| m.len());
            let modified = entry_meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64);
            entries.push(FileEntry {
                name: name.clone(),
                path: canonical_path.clone(),
                is_dir,
                size,
                modified,
                depth: depth + 1,
            });
            if is_dir && !is_symlink && !is_opaque_bundle_dir(&name) {
                if depth + 1 < options.max_depth {
                    queue.push_back((
                        canonical_root.clone(),
                        canonical_path,
                        depth + 1,
                        dir_rules.clone(),
                    ));
                } else {
                    truncated = true;
                }
            }
        }
    }
    FileIndex::with_truncated(entries, truncated)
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
#[derive(Debug, Clone)]
struct Hit {
    index: usize,
    score: i32,
    exact: bool,
    positions: Vec<usize>,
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

/// The searchable file list.
///
/// The path text is kept next to the entries so a search does not have to
/// rebuild it for every entry; matching a long list has to stay inside the
/// latency budget.
#[derive(Debug, Clone, Default)]
pub struct FileIndex {
    entries: Vec<FileEntry>,
    paths: Vec<String>,
    /// The folded name of each entry, in the same order. Both the path text and
    /// the folded name are prepared once here so a search does not rebuild them
    /// per entry; matching a long list has to stay inside the latency budget.
    keys: Vec<String>,
    /// Sorted ascending document IDs for each lowercase 3-char trigram of the
    /// entry's path (which includes its name). Accelerates substring lookups
    /// without losing fuzzy recall on small/medium indexes.
    trigrams: std::collections::HashMap<[char; 3], Vec<u32>>,
    truncated: bool,
}

impl PartialEq for FileIndex {
    fn eq(&self, other: &Self) -> bool {
        self.truncated == other.truncated
            && self.entries == other.entries
            && self.paths == other.paths
            && self.keys == other.keys
    }
}

impl Eq for FileIndex {}

impl FileIndex {
    pub fn new(entries: Vec<FileEntry>) -> Self {
        Self::with_truncated(entries, false)
    }

    pub fn with_truncated(entries: Vec<FileEntry>, truncated: bool) -> Self {
        let paths: Vec<String> = entries
            .iter()
            .map(|entry| entry.path.to_string_lossy().to_string())
            .collect();
        let keys = entries
            .iter()
            .map(|entry| entry.name.to_lowercase())
            .collect();
        let trigrams = build_trigram_index(&paths);
        FileIndex {
            entries,
            paths,
            keys,
            trigrams,
            truncated,
        }
    }

    pub fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[FileEntry] {
        &self.entries
    }

    pub fn find(&self, path: &Path) -> Option<&FileEntry> {
        let path = normalize(path.to_path_buf());
        self.entries.iter().find(|entry| entry.path == path)
    }

    /// The most recent entries first, for the empty query.
    pub fn recent(&self, limit: usize) -> Vec<&FileEntry> {
        self.recent_matching(limit, |_| true)
    }

    pub fn recent_matching(
        &self,
        limit: usize,
        matches: impl Fn(&FileEntry) -> bool,
    ) -> Vec<&FileEntry> {
        let mut entries: Vec<&FileEntry> =
            self.entries.iter().filter(|entry| matches(entry)).collect();
        entries.sort_by(|left, right| {
            right
                .modified
                .cmp(&left.modified)
                .then(left.depth.cmp(&right.depth))
                .then(left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        entries.truncate(limit);
        entries
    }

    /// Applies a batch of incremental changes deterministically.
    ///
    /// `Added` and `Modified` replace any existing entry with the same
    /// normalized path; `Deleted` removes it. The resulting index is sorted by
    /// normalized path so the order never depends on the order changes arrived.
    pub fn apply_changes(&self, changes: &[FileChange]) -> FileIndex {
        let mut map: BTreeMap<PathBuf, FileEntry> = self
            .entries
            .iter()
            .map(|entry| (normalize(entry.path.clone()), entry.clone()))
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
        let trimmed = query.trim();
        let prepared = fuzzy::prepare_query(trimmed);
        if limit == 0 {
            return Vec::new();
        }
        // Fast path: intersect trigram postings for queries of length >= 3.
        let query_chars: Vec<char> = trimmed.to_lowercase().chars().collect();
        // The full home file scope must include non-contiguous fuzzy matches,
        // even on large indexes where a bounded preview can use trigrams.
        if limit < self.entries.len() && query_chars.len() >= 3 {
            if let Some(candidates) = self.trigram_candidates(&query_chars) {
                let mut hits: Vec<Hit> = Vec::with_capacity(candidates.len().min(limit * 4));
                for doc_id in candidates {
                    let index = doc_id as usize;
                    if let Some(hit) = self.score_entry(index, trimmed, &prepared, sensitivity) {
                        hits.push(hit);
                    }
                }
                if hits.len() >= limit || self.entries.len() > 50_000 {
                    sort_hits(&mut hits, &self.entries, &self.keys);
                    hits.truncate(limit);
                    return hits
                        .into_iter()
                        .map(|hit| RankedFile {
                            entry: self.entries[hit.index].clone(),
                            score: hit.score,
                            exact: hit.exact,
                            positions: hit.positions,
                        })
                        .collect();
                }
            } else if self.entries.len() > 50_000 {
                return Vec::new();
            }
        }
        // Full scan fallback keeps fuzzy subsequence recall complete on
        // short queries and small/medium corpora.
        let mut hits: Vec<Hit> = Vec::new();
        for index in 0..self.entries.len() {
            if let Some(hit) = self.score_entry(index, trimmed, &prepared, sensitivity) {
                hits.push(hit);
            }
        }
        sort_hits(&mut hits, &self.entries, &self.keys);
        hits.truncate(limit);
        hits.into_iter()
            .map(|hit| RankedFile {
                entry: self.entries[hit.index].clone(),
                score: hit.score,
                exact: hit.exact,
                positions: hit.positions,
            })
            .collect()
    }

    fn score_entry(
        &self,
        index: usize,
        trimmed: &str,
        prepared: &[char],
        sensitivity: Sensitivity,
    ) -> Option<Hit> {
        let entry = &self.entries[index];
        let path_text = &self.paths[index];
        let name_match = fuzzy::matches_prepared(prepared, &entry.name, sensitivity);
        let (best, positions) = match name_match {
            Some(name) => {
                let positions = name.positions.clone();
                (Some(name), positions)
            }
            None => {
                if trimmed.is_empty() {
                    (
                        Some(MatchScore {
                            score: 0,
                            exact: false,
                            positions: Vec::new(),
                        }),
                        Vec::new(),
                    )
                } else if cannot_match(prepared, path_text) {
                    (None, Vec::new())
                } else {
                    match fuzzy::matches_prepared(prepared, path_text, sensitivity) {
                        Some(path) => (Some(path), Vec::new()),
                        None => (None, Vec::new()),
                    }
                }
            }
        };
        let best = best?;
        Some(Hit {
            index,
            positions,
            score: best.score,
            exact: best.exact,
        })
    }

    fn trigram_candidates(&self, query_chars: &[char]) -> Option<Vec<u32>> {
        if query_chars.len() < 3 {
            return None;
        }
        let mut lists: Vec<&[u32]> = Vec::with_capacity(query_chars.len() - 2);
        for window in query_chars.windows(3) {
            let key = [window[0], window[1], window[2]];
            let posting = self.trigrams.get(&key)?;
            lists.push(posting.as_slice());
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
}

fn build_trigram_index(paths: &[String]) -> std::collections::HashMap<[char; 3], Vec<u32>> {
    let mut map: std::collections::HashMap<[char; 3], Vec<u32>> = std::collections::HashMap::new();
    let mut doc_grams: Vec<[char; 3]> = Vec::new();
    for (doc_id, path_text) in paths.iter().enumerate() {
        let Ok(id) = u32::try_from(doc_id) else {
            break;
        };
        let chars: Vec<char> = path_text.to_lowercase().chars().collect();
        if chars.len() < 3 {
            continue;
        }
        doc_grams.clear();
        for window in chars.windows(3) {
            doc_grams.push([window[0], window[1], window[2]]);
        }
        doc_grams.sort_unstable();
        doc_grams.dedup();
        for gram in &doc_grams {
            map.entry(*gram).or_default().push(id);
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
fn sort_hits(hits: &mut [Hit], entries: &[FileEntry], keys: &[String]) {
    hits.sort_by(|left, right| {
        let left_entry = &entries[left.index];
        let right_entry = &entries[right.index];
        right
            .exact
            .cmp(&left.exact)
            .then(right.score.cmp(&left.score))
            .then(left_entry.depth.cmp(&right_entry.depth))
            .then_with(|| keys[left.index].cmp(&keys[right.index]))
            .then(left_entry.path.cmp(&right_entry.path))
    });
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
        index
            .entries()
            .iter()
            .map(|entry| entry.name.as_str())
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
        assert_eq!(main.map(|entry| entry.depth), Some(2));
        assert_eq!(main.and_then(|entry| entry.size), Some(900));
        assert_eq!(main.and_then(|entry| entry.modified), Some(300));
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
        let recent: Vec<&str> = index
            .recent(3)
            .into_iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(recent, vec!["lib.rs", "main.rs", "README.md"]);
        assert!(index.recent(0).is_empty());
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
        let names: Vec<&str> = index.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["keep.tmp", "notes.md"]);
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
        let names: Vec<&str> = merged.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["a.txt", "b.txt", "c.txt"]);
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
        let names: Vec<&str> = index.entries().iter().map(|e| e.name.as_str()).collect();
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
        let names: Vec<&str> = index.entries().iter().map(|e| e.name.as_str()).collect();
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
}
