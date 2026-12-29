//! Locates the Node.js executable used to run plugin commands.
//!
//! Plugins run in a Node.js subprocess. Resolving the interpreter by bare name
//! only works when the launcher inherits a full `PATH`; a login item or a
//! launchd job starts with a minimal environment where `node` is not found.
//! The lookup therefore scans `PATH` first and then falls back to the usual
//! install locations on both platforms.
//!
//! All decisions live in [`resolve_from`], which never touches the process
//! environment; [`resolve`] only collects the environment and delegates, so the
//! lookup order can be exercised with synthetic homes and `PATH` values.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Candidate interpreters that are checked last on Unix-like systems.
const WELL_KNOWN: [&str; 6] = [
    "/opt/homebrew/bin/node",
    "/usr/local/bin/node",
    "/usr/bin/node",
    "/opt/homebrew/opt/node/bin/node",
    "/usr/local/opt/node/bin/node",
    "/run/current-system/sw/bin/node",
];

/// Absolute Windows directories that hold `node.exe`.
const WINDOWS_WELL_KNOWN: [&str; 2] =
    [r"C:\Program Files\nodejs", r"C:\ProgramData\chocolatey\bin"];

/// Home-relative component paths of directories whose children are individual
/// version-manager installs.
const VERSION_MANAGER_ROOTS: [&[&str]; 6] = [
    &[".local", "state", "fnm_multishells"],
    &[".local", "share", "fnm", "node-versions"],
    &[".nvm", "versions", "node"],
    &[".volta", "tools", "image", "node"],
    &[".asdf", "installs", "nodejs"],
    &[".local", "share", "mise", "installs", "node"],
];

/// Windows-only version-manager roots, checked before the shared ones.
const WINDOWS_VERSION_MANAGER_ROOTS: [&[&str]; 3] = [
    &["AppData", "Local", "fnm_multishells"],
    &["AppData", "Roaming", "nvm"],
    &["scoop", "apps", "nodejs"],
];

/// Interpreters that sit directly below the home directory.
const HOME_INTERPRETERS: [&[&str]; 3] = [
    &[".volta", "bin", "node"],
    &[".asdf", "shims", "node"],
    &[".n", "bin", "node"],
];

/// Windows counterparts of [`HOME_INTERPRETERS`].
const WINDOWS_HOME_INTERPRETERS: [&[&str]; 3] = [
    &[".volta", "bin", "node.exe"],
    &[".asdf", "shims", "node.exe"],
    &[".n", "bin", "node.exe"],
];

/// Layouts of an interpreter inside a single version-manager install.
const INSTALL_LAYOUTS: [&str; 5] = [
    "bin/node",
    "installation/bin/node",
    "bin/node.exe",
    "node",
    "node.exe",
];

fn executable_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "node.exe"
    } else {
        "node"
    }
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.is_file()
            && std::fs::metadata(path)
                .map(|meta| meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
    }
    // Windows has no executable bit: any file that exists can be launched.
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// Joins path components onto `base` one at a time, so a fixture can describe a
/// Windows layout without embedding separators in a single string.
fn join_components(base: &Path, components: &[&str]) -> PathBuf {
    let mut path = base.to_path_buf();
    for component in components {
        path = path.join(component);
    }
    path
}

fn unix_version_manager_roots(home: &Path) -> Vec<PathBuf> {
    VERSION_MANAGER_ROOTS
        .iter()
        .map(|components| join_components(home, components))
        .collect()
}

fn windows_version_manager_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = WINDOWS_VERSION_MANAGER_ROOTS
        .iter()
        .map(|components| join_components(home, components))
        .collect();
    roots.extend(unix_version_manager_roots(home));
    roots
}

fn home_interpreters(home: &Path, table: &[&[&str]]) -> Vec<PathBuf> {
    table
        .iter()
        .map(|components| join_components(home, components))
        .collect()
}

/// Scans the `PATH` value for an executable named `node`.
fn scan_path(path_var: &OsStr) -> Option<PathBuf> {
    let name = executable_name();
    for directory in std::env::split_paths(path_var) {
        let candidate = directory.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Looks for an interpreter inside the given version-manager roots. These are
/// common on developer machines, and their `bin` directories are often missing
/// from the `PATH` a launcher inherits.
fn scan_roots(roots: &[PathBuf]) -> Option<PathBuf> {
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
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
            for relative in INSTALL_LAYOUTS {
                let interpreter = candidate.join(relative);
                if is_executable(&interpreter) {
                    return Some(interpreter);
                }
            }
        }
    }
    None
}

fn scan_version_managers(home: &Path) -> Option<PathBuf> {
    let roots = if cfg!(target_os = "windows") {
        windows_version_manager_roots(home)
    } else {
        unix_version_manager_roots(home)
    };
    if let Some(found) = scan_roots(&roots) {
        return Some(found);
    }
    let table: &[&[&str]] = if cfg!(target_os = "windows") {
        &WINDOWS_HOME_INTERPRETERS
    } else {
        &HOME_INTERPRETERS
    };
    home_interpreters(home, table)
        .into_iter()
        .find(|interpreter| is_executable(interpreter))
}

/// Picks the home directory: `USERPROFILE` is the Windows home and is unset on
/// Unix, where `HOME` is authoritative.
fn home_dir_from(user_profile: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    [user_profile, home]
        .into_iter()
        .flatten()
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .next()
}

fn unix_fallbacks() -> Vec<PathBuf> {
    WELL_KNOWN.iter().map(PathBuf::from).collect()
}

fn windows_fallbacks(program_files: Option<&Path>, local_appdata: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(program_files) = program_files {
        candidates.push(program_files.join("nodejs").join("node.exe"));
    }
    if let Some(local_appdata) = local_appdata {
        candidates.push(
            local_appdata
                .join("Programs")
                .join("nodejs")
                .join("node.exe"),
        );
    }
    candidates.extend(
        WINDOWS_WELL_KNOWN
            .iter()
            .map(|dir| Path::new(dir).join("node.exe")),
    );
    candidates
}

/// Resolves the interpreter without reading the environment.
///
/// `override_var` wins when it points at an executable, then `PATH`, then the
/// version-manager installs below `home`, and finally the platform `fallbacks`.
pub fn resolve_from(
    override_var: Option<&OsStr>,
    path_var: Option<&OsStr>,
    home: Option<&Path>,
    fallbacks: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(override_var) = override_var {
        let candidate = PathBuf::from(override_var);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    if let Some(path_var) = path_var {
        if let Some(found) = scan_path(path_var) {
            return Some(found);
        }
    }
    if let Some(home) = home {
        if let Some(found) = scan_version_managers(home) {
            return Some(found);
        }
    }
    for candidate in fallbacks {
        if is_executable(candidate) {
            return Some(candidate.clone());
        }
    }
    None
}

/// Returns the Node.js executable to use, if one can be found.
pub fn resolve() -> Option<PathBuf> {
    let home = home_dir_from(
        std::env::var_os("USERPROFILE").as_deref(),
        std::env::var_os("HOME").as_deref(),
    );
    let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let local_appdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let fallbacks = if cfg!(target_os = "windows") {
        windows_fallbacks(program_files.as_deref(), local_appdata.as_deref())
    } else {
        unix_fallbacks()
    };
    resolve_from(
        std::env::var_os("FLICKDASH_NODE").as_deref(),
        std::env::var_os("PATH").as_deref(),
        home.as_deref(),
        &fallbacks,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SCRATCH_COUNTER: AtomicU32 = AtomicU32::new(0);

    struct Scratch {
        root: PathBuf,
    }

    impl Scratch {
        fn new() -> Self {
            let index = SCRATCH_COUNTER.fetch_add(1, Ordering::SeqCst);
            let root = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target")
                .join(format!(
                    "flickdash-node-{}-{}-{}",
                    std::process::id(),
                    index,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                ));
            std::fs::create_dir(&root).expect("create scratch root");
            Self { root }
        }

        fn path(&self) -> &Path {
            &self.root
        }

        /// Creates the directory `components` below the scratch root.
        fn dir(&mut self, components: &[&str]) -> PathBuf {
            let mut path = self.root.clone();
            for component in components {
                path = path.join(component);
                if !path.is_dir() {
                    std::fs::create_dir(&path).expect("create directory");
                }
            }
            path
        }

        /// Creates an executable stand-in for the `node` binary.
        fn executable(&mut self, components: &[&str]) -> PathBuf {
            let (name, parents) = components.split_last().expect("at least one component");
            let parent = self.dir(parents);
            let path = parent.join(name);
            std::fs::write(&path, b"node").expect("write interpreter");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .expect("chmod interpreter");
            }
            path
        }

        fn set_modified(&self, path: &Path, seconds: u64) {
            let mut options = std::fs::OpenOptions::new();
            #[cfg(windows)]
            {
                // A directory can only be opened with the backup semantics
                // flag, and changing its timestamp needs the attribute
                // access right rather than a data handle.
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
                const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
                if path.is_dir() {
                    options.access_mode(FILE_WRITE_ATTRIBUTES);
                    options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
                } else {
                    options.write(true);
                }
            }
            #[cfg(not(windows))]
            {
                options.read(true);
            }
            let handle = options.open(path).expect("open for mtime");
            handle
                .set_modified(
                    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
                )
                .expect("set mtime");
        }
    }

    fn path_var(directories: &[&Path]) -> std::ffi::OsString {
        std::env::join_paths(directories.iter().copied()).expect("join paths")
    }

    #[test]
    fn finds_an_interpreter_or_reports_none() {
        // The test host always has a Node.js available for the plugin tests.
        assert!(resolve().is_some());
    }

    #[test]
    fn well_known_candidates_are_absolute() {
        if cfg!(target_os = "windows") {
            for candidate in WINDOWS_WELL_KNOWN {
                assert!(Path::new(candidate).is_absolute());
            }
            return;
        }
        for candidate in WELL_KNOWN {
            assert!(candidate.starts_with('/'));
            assert!(Path::new(candidate).is_absolute());
        }
    }

    #[test]
    fn version_manager_roots_are_relative_to_home() {
        for components in VERSION_MANAGER_ROOTS
            .iter()
            .chain(WINDOWS_VERSION_MANAGER_ROOTS.iter())
            .chain(HOME_INTERPRETERS.iter())
            .chain(WINDOWS_HOME_INTERPRETERS.iter())
        {
            assert!(!components.is_empty());
            assert!(!Path::new(components[0]).is_absolute());
        }
    }

    #[test]
    fn home_directory_prefers_user_profile() {
        assert_eq!(
            home_dir_from(
                Some(OsStr::new(r"C:\Users\jerry")),
                Some(OsStr::new("/Users/jerry"))
            ),
            Some(PathBuf::from(r"C:\Users\jerry"))
        );
        assert_eq!(
            home_dir_from(None, Some(OsStr::new("/Users/jerry"))),
            Some(PathBuf::from("/Users/jerry"))
        );
        assert_eq!(
            home_dir_from(Some(OsStr::new("")), Some(OsStr::new("/Users/jerry"))),
            Some(PathBuf::from("/Users/jerry"))
        );
        assert_eq!(home_dir_from(None, None), None);
    }

    #[test]
    fn path_hit_wins_over_version_manager() {
        let mut scratch = Scratch::new();
        let home = scratch.path().join("home");
        let on_path = scratch.executable(&["bin", executable_name()]);
        let managed = scratch.executable(&[
            "home",
            ".nvm",
            "versions",
            "node",
            "v22.1.0",
            "bin",
            executable_name(),
        ]);
        assert_eq!(home.parent(), Some(scratch.path()));

        let found = resolve_from(
            None,
            Some(&path_var(&[&scratch.path().join("bin")])),
            Some(&home),
            &[],
        )
        .expect("interpreter");
        assert_eq!(found, on_path);
        assert_ne!(found, managed);
    }

    #[test]
    fn version_manager_prefers_newest_install() {
        let mut scratch = Scratch::new();
        let old = scratch.executable(&[
            "home",
            ".nvm",
            "versions",
            "node",
            "v22.1.0",
            "bin",
            executable_name(),
        ]);
        let new = scratch.executable(&[
            "home",
            ".nvm",
            "versions",
            "node",
            "v18.0.0",
            "bin",
            executable_name(),
        ]);
        let home = scratch.path().join("home");
        let older = ["home", ".nvm", "versions", "node", "v22.1.0"];
        let newer = ["home", ".nvm", "versions", "node", "v18.0.0"];
        scratch.set_modified(&join_components(scratch.path(), &older), 1_600_000_000);
        scratch.set_modified(&join_components(scratch.path(), &newer), 1_700_000_000);

        let found = resolve_from(None, None, Some(&home), &[]).expect("interpreter");
        assert_eq!(found, new);
        assert_ne!(found, old);
    }

    #[test]
    fn unix_relative_layouts_are_found() {
        let mut scratch = Scratch::new();
        let asdf = scratch.executable(&[
            "home",
            ".asdf",
            "installs",
            "nodejs",
            "22.1.0",
            "installation",
            "bin",
            "node",
        ]);
        let home = scratch.path().join("home");
        assert_eq!(scan_roots(&unix_version_manager_roots(&home)), Some(asdf));

        let mut scratch = Scratch::new();
        let mise = scratch.executable(&[
            "home", ".local", "share", "mise", "installs", "node", "22.1.0", "bin", "node",
        ]);
        let home = scratch.path().join("home");
        assert_eq!(resolve_from(None, None, Some(&home), &[]), Some(mise));
    }

    #[test]
    fn windows_relative_layouts_are_found() {
        let mut scratch = Scratch::new();
        let fnm = scratch.executable(&[
            "home",
            "AppData",
            "Local",
            "fnm_multishells",
            "4242",
            "bin",
            "node.exe",
        ]);
        let home = scratch.path().join("home");
        assert_eq!(scan_roots(&windows_version_manager_roots(&home)), Some(fnm));

        let mut scratch = Scratch::new();
        let nvm = scratch.executable(&["home", "AppData", "Roaming", "nvm", "v22.1.0", "node.exe"]);
        let home = scratch.path().join("home");
        assert_eq!(scan_roots(&windows_version_manager_roots(&home)), Some(nvm));

        let mut scratch = Scratch::new();
        let scoop = scratch.executable(&["home", "scoop", "apps", "nodejs", "current", "node.exe"]);
        let home = scratch.path().join("home");
        assert_eq!(
            scan_roots(&windows_version_manager_roots(&home)),
            Some(scoop)
        );

        let mut scratch = Scratch::new();
        let volta = scratch.executable(&["home", ".volta", "bin", "node.exe"]);
        let home = scratch.path().join("home");
        assert_eq!(
            home_interpreters(&home, &WINDOWS_HOME_INTERPRETERS)
                .into_iter()
                .find(|candidate| is_executable(candidate)),
            Some(volta)
        );
    }

    #[test]
    fn windows_fallbacks_cover_known_install_locations() {
        let candidates = windows_fallbacks(
            Some(Path::new(r"C:\Program Files")),
            Some(Path::new(r"C:\Users\jerry\AppData\Local")),
        );
        assert_eq!(
            candidates,
            vec![
                Path::new(r"C:\Program Files")
                    .join("nodejs")
                    .join("node.exe"),
                Path::new(r"C:\Users\jerry\AppData\Local")
                    .join("Programs")
                    .join("nodejs")
                    .join("node.exe"),
                Path::new(WINDOWS_WELL_KNOWN[0]).join("node.exe"),
                Path::new(WINDOWS_WELL_KNOWN[1]).join("node.exe"),
            ]
        );
        assert_eq!(windows_fallbacks(None, None).len(), 2);
    }

    #[test]
    fn override_wins_and_missing_override_falls_back() {
        let mut scratch = Scratch::new();
        let explicit = scratch.executable(&["custom", executable_name()]);
        let on_path = scratch.executable(&["bin", executable_name()]);
        let home = scratch.path().join("home");
        let paths = path_var(&[&scratch.path().join("bin")]);

        assert_eq!(
            resolve_from(
                Some(explicit.as_os_str()),
                Some(&paths),
                Some(&home),
                &unix_fallbacks()
            ),
            Some(explicit.clone())
        );

        let missing = scratch
            .path()
            .join("does-not-exist")
            .join(executable_name());
        assert!(!missing.exists());
        assert_eq!(
            resolve_from(
                Some(missing.as_os_str()),
                Some(&paths),
                Some(&home),
                &unix_fallbacks()
            ),
            Some(on_path)
        );
    }

    #[test]
    fn fallbacks_are_used_when_nothing_else_matches() {
        let mut scratch = Scratch::new();
        let home = scratch.path().join("home");
        let fallback = scratch.executable(&["opt", "node"]);
        assert_eq!(
            resolve_from(
                None,
                Some(&path_var(&[])),
                Some(&home),
                std::slice::from_ref(&fallback)
            ),
            Some(fallback.clone())
        );
        assert_eq!(
            resolve_from(None, None, None, &[scratch.path().join("nope")]),
            None
        );
    }

    #[test]
    fn returns_none_when_no_interpreter_exists() {
        let mut scratch = Scratch::new();
        let home = scratch.dir(&["home"]);
        let empty = path_var(&[scratch.path()]);
        assert_eq!(resolve_from(None, Some(&empty), Some(&home), &[]), None);
        assert_eq!(resolve_from(None, None, Some(&home), &[]), None);
        assert_eq!(resolve_from(None, None, None, &[]), None);
        assert_eq!(
            resolve_from(Some(&empty), Some(&empty), Some(&home), &[]),
            None
        );
    }

    #[test]
    fn scan_path_skips_missing_and_non_executable_entries() {
        let mut scratch = Scratch::new();
        let directory = scratch.dir(&["bin"]);
        assert_eq!(scan_path(&path_var(&[&directory])), None);
        // On Unix the executable bit decides whether an entry is an
        // interpreter. Windows has no such bit, so a plain file is
        // accepted there and only a missing entry can be skipped.
        let plain = directory.join(executable_name());
        std::fs::write(&plain, b"not executable").expect("write");
        if cfg!(target_os = "windows") {
            assert_eq!(scan_path(&path_var(&[&directory])), Some(plain));
            return;
        }
        assert_eq!(scan_path(&path_var(&[&directory])), None);
        let interpreter = scratch.executable(&["bin", executable_name()]);
        assert_eq!(scan_path(&path_var(&[&directory])), Some(interpreter));
    }
}
