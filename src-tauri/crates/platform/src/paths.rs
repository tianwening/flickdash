//! Platform independent path and display name helpers.
//!
//! Windows is the only platform that uses these today, but nothing here calls
//! into the operating system: every function is pure so the launcher's path
//! rules stay testable on macOS, where the whole test suite runs.

use std::fmt;
use std::path::PathBuf;

/// How many directory levels below a search scope are still scanned.
pub const MAX_SCOPE_DEPTH: usize = 3;

/// Start Menu programs directory, relative to a `ProgramData`/`APPDATA` root.
pub const START_MENU_PROGRAMS: &str = "Microsoft\\Windows\\Start Menu\\Programs";

/// Environment variables that hold the two Start Menu roots.
pub const START_MENU_ENV_KEYS: [&str; 2] = ["ProgramData", "APPDATA"];

const SHORTCUT_EXTENSION: &str = "lnk";

/// Trailing decorations Explorer adds to shortcut file names.
const SHORTCUT_SUFFIXES: [&str; 6] = [
    " - shortcut",
    " \u{2013} shortcut",
    " \u{2014} shortcut",
    " - \u{5feb}\u{6377}\u{65b9}\u{5f0f}",
    " \u{2013} \u{5feb}\u{6377}\u{65b9}\u{5f0f}",
    "-\u{5feb}\u{6377}\u{65b9}\u{5f0f}",
];

/// Characters a Windows file name may not contain.
const ILLEGAL_NAME_CHARS: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Removes the `.lnk` extension from a shortcut file name and cleans the rest
/// into something presentable as an application title.
pub fn shortcut_display_name(file_name: &str) -> Option<String> {
    let stem = file_name
        .rsplit_once('.')
        .filter(|(_, extension)| extension.eq_ignore_ascii_case(SHORTCUT_EXTENSION))
        .map_or(file_name, |(stem, _)| stem);
    clean_display_name(stem)
}

/// Turns a raw file name or stem into a display name: known "shortcut"
/// decorations and characters that cannot appear in a file name are dropped,
/// the result is trimmed, and an empty result becomes `None`.
pub fn clean_display_name(raw: &str) -> Option<String> {
    let mut value = strip_shortcut_suffixes(raw);
    let cleaned: String = value
        .chars()
        .filter(|character| !ILLEGAL_NAME_CHARS.contains(character) && !character.is_control())
        .collect();
    value = cleaned.trim().trim_end_matches(['.', ' ']).trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn strip_shortcut_suffixes(raw: &str) -> &str {
    let mut value = raw;
    loop {
        let trimmed = value.trim_end();
        if ["- shortcut", "- 快捷方式", "-快捷方式"]
            .iter()
            .any(|suffix| trimmed.trim_start().eq_ignore_ascii_case(suffix))
        {
            return "";
        }
        let Some(suffix) = SHORTCUT_SUFFIXES
            .iter()
            .find(|suffix| ends_with_ignore_ascii_case(trimmed, suffix))
        else {
            return trimmed;
        };
        let cut = trimmed.len() - suffix.len();
        if !trimmed.is_char_boundary(cut) {
            return trimmed;
        }
        value = &trimmed[..cut];
    }
}

fn ends_with_ignore_ascii_case(value: &str, suffix: &str) -> bool {
    let Some(start) = value.len().checked_sub(suffix.len()) else {
        return false;
    };
    if !value.is_char_boundary(start) {
        return false;
    }
    value[start..].eq_ignore_ascii_case(suffix)
}

/// True for `.lnk` file names, ignoring the case of the extension.
pub fn is_shortcut_file_name(file_name: &str) -> bool {
    file_name
        .rsplit_once('.')
        .map(|(_, extension)| extension.eq_ignore_ascii_case(SHORTCUT_EXTENSION))
        .unwrap_or(false)
}

/// The part of a Windows path that precedes the first real component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathPrefix {
    /// `C:` style drive letter.
    Drive(char),
    /// `\\server\share` style network path.
    Unc { server: String, share: String },
}

/// A Windows path reduced to a comparable form: separators unified to `\`,
/// redundant separators, `.` and resolvable `..` removed, and no trailing
/// separator except on a drive root.
#[derive(Debug, Clone)]
pub struct NormalizedPath {
    prefix: Option<PathPrefix>,
    rooted: bool,
    components: Vec<String>,
}

impl NormalizedPath {
    /// Parses a Windows style path. Returns `None` for empty input and for
    /// UNC paths that are missing either the server or the share.
    pub fn parse(raw: &str) -> Option<Self> {
        let text = raw.trim();
        if text.is_empty() {
            return None;
        }
        let unified = text.replace('/', "\\");
        let drive = drive_letter(&unified);
        let tail = if drive.is_some() {
            &unified[2..]
        } else {
            &unified
        };
        let rooted = tail.starts_with('\\');
        let mut segments = tail.split('\\').filter(|segment| !segment.is_empty());
        let prefix = if unified.starts_with("\\\\") {
            Some(PathPrefix::Unc {
                server: segments.next()?.into(),
                share: segments.next()?.into(),
            })
        } else {
            drive.map(PathPrefix::Drive)
        };

        let components = resolve_components(segments, rooted);
        if prefix.is_none() && !rooted && components.is_empty() {
            return None;
        }
        Some(Self {
            prefix,
            rooted,
            components,
        })
    }

    pub fn prefix(&self) -> Option<&PathPrefix> {
        self.prefix.as_ref()
    }

    /// True for `\\server\share` paths, which keep their prefix untouched.
    pub fn is_unc(&self) -> bool {
        matches!(self.prefix, Some(PathPrefix::Unc { .. }))
    }

    /// True when the path is anchored at a root rather than being relative.
    pub fn is_rooted(&self) -> bool {
        self.rooted
    }

    pub fn components(&self) -> &[String] {
        &self.components
    }

    /// Case folded form, suitable for hashing and equality checks.
    pub fn key(&self) -> String {
        self.to_windows_string().to_lowercase()
    }

    /// Renders the canonical Windows spelling.
    pub fn to_windows_string(&self) -> String {
        let tail = self.components.join("\\");
        match &self.prefix {
            Some(PathPrefix::Drive(drive)) => {
                let drive = drive.to_ascii_uppercase();
                if self.components.is_empty() {
                    return if self.rooted {
                        format!("{drive}:\\")
                    } else {
                        format!("{drive}:")
                    };
                }
                if self.rooted {
                    format!("{drive}:\\{tail}")
                } else {
                    format!("{drive}:{tail}")
                }
            }
            Some(PathPrefix::Unc { server, share }) => {
                if self.components.is_empty() {
                    format!("\\\\{server}\\{share}")
                } else {
                    format!("\\\\{server}\\{share}\\{tail}")
                }
            }
            None => {
                if self.components.is_empty() {
                    "\\".to_string()
                } else if self.rooted {
                    format!("\\{tail}")
                } else {
                    tail
                }
            }
        }
    }
}

impl fmt::Display for NormalizedPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_windows_string())
    }
}

impl PartialEq for NormalizedPath {
    /// Windows compares paths without regard to case, so `C:\A` and `c:/a`
    /// describe the same location.
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for NormalizedPath {}

fn drive_letter(unified: &str) -> Option<char> {
    let bytes = unified.as_bytes();
    if bytes.len() < 2 || bytes[1] != b':' {
        return None;
    }
    let drive = bytes[0] as char;
    if drive.is_ascii_alphabetic() {
        Some(drive.to_ascii_uppercase())
    } else {
        None
    }
}

fn resolve_components<'a>(segments: impl Iterator<Item = &'a str>, rooted: bool) -> Vec<String> {
    let mut components: Vec<String> = Vec::new();
    for segment in segments {
        if segment == "." {
            continue;
        }
        if segment == ".." {
            if components.last().is_some_and(|last| last != "..") {
                components.pop();
            } else if !rooted {
                components.push("..".to_string());
            }
            continue;
        }
        components.push(segment.to_string());
    }
    components
}

/// Normalizes a Windows path, keeping the drive letter upper case, unifying
/// separators and dropping a trailing separator.
pub fn normalize_windows_path(raw: &str) -> Option<String> {
    NormalizedPath::parse(raw).map(|path| path.to_windows_string())
}

/// Lower cased normalization key used to de-duplicate paths. Falls back to the
/// separator unified input for values that are not parseable Windows paths.
pub fn normalized_key(raw: &str) -> String {
    match NormalizedPath::parse(raw) {
        Some(path) => path.key(),
        None => fallback_key(raw),
    }
}

/// Compares two Windows paths, ignoring the case of drive letters, separators
/// and trailing separators.
pub fn paths_equal(left: &str, right: &str) -> bool {
    normalized_key(left) == normalized_key(right)
}

fn fallback_key(raw: &str) -> String {
    raw.trim().replace('/', "\\").to_lowercase()
}

/// Builds the Start Menu program scopes from an injected environment lookup,
/// so tests can supply synthetic `ProgramData` and `APPDATA` roots.
pub fn start_menu_scopes(environment: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let mut scopes: Vec<PathBuf> = Vec::new();
    for key in START_MENU_ENV_KEYS {
        let Some(root) = environment(key) else {
            continue;
        };
        let text = root.to_string_lossy();
        if text.trim().is_empty() {
            continue;
        }
        let scope = scope_from_root(&text);
        if !scopes
            .iter()
            .any(|existing| paths_equal(&existing.to_string_lossy(), &scope))
        {
            scopes.push(PathBuf::from(scope));
        }
    }
    scopes
}

fn scope_from_root(root: &str) -> String {
    let base = normalize_windows_path(root).unwrap_or_else(|| root.trim().to_string());
    let base = base.trim_end_matches('\\');
    if base.is_empty() {
        START_MENU_PROGRAMS.to_string()
    } else {
        format!("{base}\\{START_MENU_PROGRAMS}")
    }
}

/// Number of directory levels between a scope root and a path inside it. A
/// direct child of the scope has depth `0`. Returns `None` when the path is
/// not inside the scope or is the scope itself.
pub fn scope_relative_depth(scope: &str, path: &str) -> Option<usize> {
    let scope = NormalizedPath::parse(scope)?;
    let path = NormalizedPath::parse(path)?;
    if !same_prefix(&scope, &path) || scope.is_rooted() != path.is_rooted() {
        return None;
    }
    let scope_components = scope.components();
    if path.components().len() <= scope_components.len() {
        return None;
    }
    let matches = path
        .components()
        .iter()
        .zip(scope_components)
        .all(|(candidate, expected)| candidate.eq_ignore_ascii_case(expected));
    if !matches {
        return None;
    }
    Some(path.components().len() - scope_components.len() - 1)
}

/// True when the path lives somewhere below the scope.
pub fn is_within_scope(scope: &str, path: &str) -> bool {
    scope_relative_depth(scope, path).is_some()
}

/// True when the path is inside the scope and no deeper than
/// [`MAX_SCOPE_DEPTH`] directory levels below it.
pub fn is_within_max_depth(scope: &str, path: &str) -> bool {
    scope_relative_depth(scope, path).is_some_and(depth_allowed)
}

/// Recursion guard for directory walks: the scan reads the scope root and up
/// to [`MAX_SCOPE_DEPTH`] nested directories.
pub fn depth_allowed(depth: usize) -> bool {
    depth <= MAX_SCOPE_DEPTH
}

fn same_prefix(left: &NormalizedPath, right: &NormalizedPath) -> bool {
    match (left.prefix(), right.prefix()) {
        (Some(PathPrefix::Drive(one)), Some(PathPrefix::Drive(two))) => {
            one.eq_ignore_ascii_case(two)
        }
        (
            Some(PathPrefix::Unc {
                server: left_server,
                share: left_share,
            }),
            Some(PathPrefix::Unc {
                server: right_server,
                share: right_share,
            }),
        ) => {
            left_server.eq_ignore_ascii_case(right_server)
                && left_share.eq_ignore_ascii_case(right_share)
        }
        (None, None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_shortcut_titles() {
        assert_eq!(
            shortcut_display_name("Notepad - Shortcut.lnk").as_deref(),
            Some("Notepad")
        );
        assert_eq!(
            shortcut_display_name("记事本 - 快捷方式.lnk").as_deref(),
            Some("记事本")
        );
        assert_eq!(
            clean_display_name("Deep - Shortcut - Shortcut").as_deref(),
            Some("Deep")
        );
        assert_eq!(
            clean_display_name("WeChat 微信").as_deref(),
            Some("WeChat 微信")
        );
    }

    #[test]
    fn rejects_empty_and_illegal_titles() {
        assert_eq!(clean_display_name(" - Shortcut"), None);
        assert_eq!(clean_display_name("   "), None);
        assert_eq!(clean_display_name(""), None);
        assert_eq!(shortcut_display_name("- 快捷方式.lnk"), None);
        assert_eq!(
            clean_display_name("Bad<>:\"/\\|?*Name").as_deref(),
            Some("BadName")
        );
        assert_eq!(clean_display_name("tab\tname").as_deref(), Some("tabname"));
        assert_eq!(clean_display_name("Setup...").as_deref(), Some("Setup"));
        assert_eq!(clean_display_name("  Padded  ").as_deref(), Some("Padded"));
    }

    #[test]
    fn detects_shortcut_extension() {
        assert!(is_shortcut_file_name("App.lnk"));
        assert!(is_shortcut_file_name("App.LNK"));
        assert!(!is_shortcut_file_name("App.exe"));
        assert!(!is_shortcut_file_name("App"));
        assert_eq!(shortcut_display_name("App.exe").as_deref(), Some("App.exe"));
    }

    #[test]
    fn normalizes_drive_letter_case_and_separators() {
        assert_eq!(
            normalize_windows_path("c:/users/jerry/appdata").as_deref(),
            Some("C:\\users\\jerry\\appdata")
        );
        assert!(paths_equal(
            "C:\\Program Files\\App",
            "c:/program files/app"
        ));
        assert!(!paths_equal(
            "C:\\Program Files\\App",
            "D:\\Program Files\\App"
        ));
        assert_eq!(
            NormalizedPath::parse("c:\\a").map(|path| path.prefix().cloned()),
            Some(Some(PathPrefix::Drive('C')))
        );
    }

    #[test]
    fn normalizes_trailing_separators_and_dots() {
        assert_eq!(
            normalize_windows_path("C:\\a\\b\\\\").as_deref(),
            Some("C:\\a\\b")
        );
        assert_eq!(
            normalize_windows_path("C:\\a\\b/").as_deref(),
            Some("C:\\a\\b")
        );
        assert_eq!(normalize_windows_path("C:\\").as_deref(), Some("C:\\"));
        assert_eq!(normalize_windows_path("\\").as_deref(), Some("\\"));
        assert_eq!(
            normalize_windows_path("C:\\a\\.\\b\\..\\c").as_deref(),
            Some("C:\\a\\c")
        );
        assert_eq!(normalize_windows_path("..\\a").as_deref(), Some("..\\a"));
        assert_eq!(
            normalize_windows_path("C:\\..\\a").as_deref(),
            Some("C:\\a")
        );
    }

    #[test]
    fn keeps_unc_prefix() {
        let parsed = NormalizedPath::parse("\\\\Server\\Share\\Dir\\App.lnk").expect("unc path");
        assert!(parsed.is_unc());
        assert!(parsed.is_rooted());
        assert_eq!(
            parsed.prefix(),
            Some(&PathPrefix::Unc {
                server: "Server".into(),
                share: "Share".into()
            })
        );
        assert_eq!(
            parsed.to_windows_string(),
            "\\\\Server\\Share\\Dir\\App.lnk"
        );
        assert!(paths_equal("\\\\server\\share\\dir", "//SERVER/Share/dir/"));
        assert!(!paths_equal("\\\\server\\share", "\\\\server\\other"));
        assert_eq!(normalize_windows_path("\\\\server"), None);
        assert_eq!(
            normalize_windows_path("\\\\server\\share").as_deref(),
            Some("\\\\server\\share")
        );
    }

    #[test]
    fn rejects_empty_paths() {
        assert_eq!(normalize_windows_path(""), None);
        assert_eq!(normalize_windows_path("   "), None);
        assert!(!paths_equal("", "C:\\a"));
        assert_eq!(normalized_key(""), "");
        assert_eq!(normalized_key("  /a/b "), "\\a\\b");
    }

    #[test]
    fn compares_paths_ignoring_case() {
        let left = NormalizedPath::parse("C:\\Users\\Jerry").expect("left");
        let right = NormalizedPath::parse("c:/users/jerry").expect("right");
        assert_eq!(left, right);
        assert_eq!(left.key(), "c:\\users\\jerry");
    }

    #[test]
    fn builds_start_menu_scopes_from_injected_environment() {
        let scopes = start_menu_scopes(|key| match key {
            "ProgramData" => Some(PathBuf::from("c:\\ProgramData\\")),
            "APPDATA" => Some(PathBuf::from("C:\\Users\\jerry\\AppData\\Roaming")),
            _ => None,
        });
        assert_eq!(
            scopes,
            vec![
                PathBuf::from("C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs"),
                PathBuf::from(
                    "C:\\Users\\jerry\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs"
                ),
            ]
        );
    }

    #[test]
    fn skips_missing_and_empty_environment_values() {
        assert!(start_menu_scopes(|_| None).is_empty());
        let scopes = start_menu_scopes(|key| {
            if key == "APPDATA" {
                Some(PathBuf::from("   "))
            } else {
                Some(PathBuf::from("C:\\ProgramData"))
            }
        });
        assert_eq!(scopes.len(), 1);
        let duplicated = start_menu_scopes(|_| Some(PathBuf::from("c:\\ProgramData")));
        assert_eq!(duplicated.len(), 1);
    }

    #[test]
    fn measures_scope_depth() {
        let scope = "C:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs";
        assert_eq!(
            scope_relative_depth(scope, &format!("{scope}\\Notepad.lnk")),
            Some(0)
        );
        assert_eq!(
            scope_relative_depth(scope, &format!("{scope}\\A\\B\\C\\Notepad.lnk")),
            Some(3)
        );
        assert!(is_within_max_depth(
            scope,
            &format!("{scope}\\A\\B\\C\\Notepad.lnk")
        ));
        assert!(!is_within_max_depth(
            scope,
            &format!("{scope}\\A\\B\\C\\D\\Notepad.lnk")
        ));
        assert_eq!(
            scope_relative_depth(scope, &format!("{scope}\\A\\B\\C\\D\\Notepad.lnk")),
            Some(4)
        );
        assert_eq!(scope_relative_depth(scope, scope), None);
        assert!(!is_within_scope(
            scope,
            "c:\\programdata\\microsoft\\windows"
        ));
        assert!(!is_within_scope(
            scope,
            "D:\\ProgramData\\Microsoft\\Windows\\Start Menu\\Programs\\A.lnk"
        ));
        assert!(is_within_scope(
            scope,
            "c:/programdata/microsoft/windows/start menu/programs/accessories/paint.lnk"
        ));
    }

    #[test]
    fn depth_guard_matches_max_scope_depth() {
        assert!(depth_allowed(MAX_SCOPE_DEPTH));
        assert!(!depth_allowed(MAX_SCOPE_DEPTH + 1));
    }
}
