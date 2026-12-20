//! Locates the Node.js executable used to run plugin commands.
//!
//! Plugins run in a Node.js subprocess. Resolving the interpreter by bare name
//! only works when the launcher inherits a full `PATH`; a login item or a
//! launchd job starts with a minimal environment where `node` is not found.
//! The lookup therefore scans `PATH` first and then falls back to the usual
//! install locations on both platforms.

use std::path::{Path, PathBuf};

/// Candidate interpreters that are checked when `PATH` does not contain one.
const WELL_KNOWN: [&str; 6] = [
    "/opt/homebrew/bin/node",
    "/usr/local/bin/node",
    "/usr/bin/node",
    "/opt/homebrew/opt/node/bin/node",
    "/usr/local/opt/node/bin/node",
    "/run/current-system/sw/bin/node",
];

/// Directories below the home directory that hold version managers. Each entry
/// is a directory whose children may contain a `bin/node`.
const VERSION_MANAGER_ROOTS: [&str; 6] = [
    ".local/state/fnm_multishells",
    ".local/share/fnm/node-versions",
    ".nvm/versions/node",
    ".volta/tools/image/node",
    ".asdf/installs/nodejs",
    ".local/share/mise/installs/node",
];

fn executable_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "node.exe"
    } else {
        "node"
    }
}

fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn scan_path() -> Option<PathBuf> {
    let name = executable_name();
    let paths = std::env::var_os("PATH")?;
    for directory in std::env::split_paths(&paths) {
        let candidate = directory.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Looks for an interpreter installed by a version manager. These are common
/// on developer machines, and their `bin` directories are often missing from
/// the `PATH` a launcher inherits.
fn scan_version_managers() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    for root in VERSION_MANAGER_ROOTS {
        let directory = home.join(root);
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut candidates: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        // Prefer the most recently modified installation.
        candidates.sort_by_key(|path| {
            std::fs::metadata(path)
                .and_then(|meta| meta.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        });
        candidates.reverse();
        for candidate in candidates {
            for relative in ["bin/node", "installation/bin/node", "bin/node.exe"] {
                let interpreter = candidate.join(relative);
                if is_executable(&interpreter) {
                    return Some(interpreter);
                }
            }
        }
    }
    for relative in [".volta/bin/node", ".asdf/shims/node", ".n/bin/node"] {
        let interpreter = home.join(relative);
        if is_executable(&interpreter) {
            return Some(interpreter);
        }
    }
    None
}

/// Returns the Node.js executable to use, if one can be found.
pub fn resolve() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FLICKDASH_NODE") {
        let path = PathBuf::from(path);
        if is_executable(&path) {
            return Some(path);
        }
    }
    if let Some(found) = scan_path() {
        return Some(found);
    }
    if let Some(found) = scan_version_managers() {
        return Some(found);
    }
    if cfg!(target_os = "windows") {
        if let Some(program_files) = std::env::var_os("ProgramFiles") {
            let candidate = PathBuf::from(program_files).join("nodejs").join("node.exe");
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local)
                .join("Programs")
                .join("nodejs")
                .join("node.exe");
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    } else {
        for candidate in WELL_KNOWN {
            let path = PathBuf::from(candidate);
            if is_executable(&path) {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_an_interpreter_or_reports_none() {
        // The test host always has a Node.js available for the plugin tests.
        assert!(resolve().is_some());
    }

    #[test]
    fn well_known_candidates_are_absolute() {
        for candidate in WELL_KNOWN {
            assert!(candidate.starts_with('/'));
        }
    }

    #[test]
    fn version_manager_roots_are_relative_to_home() {
        for candidate in VERSION_MANAGER_ROOTS {
            assert!(!candidate.starts_with('/'));
        }
    }
}
