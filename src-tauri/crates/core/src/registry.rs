use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::manifest::{ExtensionManifest, Platform};
use crate::model::{Command, PluginMode};
use crate::store::Store;

const MAX_BYTES: u64 = 64 * 1024 * 1024;
const MAX_ENTRIES: usize = 512;
static NEXT: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct Plugin {
    pub id: String,
    pub version: Option<String>,
    pub enabled: bool,
}

fn valid_component(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 200
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|ch| ch.is_control() || "\\/:*?\"<>|[]".contains(ch))
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.as_bytes()[3].is_ascii_digit())
}

fn real_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other("expected a directory"));
    }
    Ok(())
}

fn unique_dir(parent: &Path) -> io::Result<PathBuf> {
    real_dir(parent)?;
    loop {
        let path = parent.join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

fn write_entry(target: &Path, reader: impl Read, remaining: &mut u64) -> io::Result<()> {
    real_dir(target.parent().unwrap())?;
    let mut file = File::create_new(target)?;
    let size = io::copy(&mut reader.take(*remaining + 1), &mut file)?;
    *remaining = remaining
        .checked_sub(size)
        .ok_or_else(|| io::Error::other("plugin too large"))?;
    file.flush()
}

fn copy_directory(source: &Path, stage: &Path) -> io::Result<()> {
    let mut remaining = MAX_BYTES;
    let mut count = 0;
    let mut pending = vec![(source.to_owned(), stage.to_owned(), 0)];
    while let Some((directory, destination, depth)) = pending.pop() {
        for item in fs::read_dir(directory)? {
            let item = item?;
            count += 1;
            if count > MAX_ENTRIES
                || depth >= 16
                || !item.file_name().to_str().is_some_and(valid_component)
            {
                return Err(io::Error::other("invalid plugin tree"));
            }
            let target = destination.join(item.file_name());
            let kind = item.file_type()?;
            if kind.is_dir() {
                pending.push((item.path(), target, depth + 1));
            } else if kind.is_file() {
                write_entry(&target, File::open(item.path())?, &mut remaining)?;
            } else {
                return Err(io::Error::other("links and special files are unsupported"));
            }
        }
    }
    Ok(())
}

fn tar() -> Process {
    Process::new(if cfg!(windows) {
        "tar.exe"
    } else {
        "/usr/bin/tar"
    })
}

fn archive_stream(
    source: &Path,
    member: Option<&str>,
    read: impl FnOnce(std::process::ChildStdout) -> io::Result<()>,
) -> io::Result<()> {
    let mut process = tar();
    process
        .arg(if member.is_some() { "-xOf" } else { "-tf" })
        .arg(source);
    if let Some(name) = member {
        process.arg("--").arg(name);
    }
    let mut child = process
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = read(child.stdout.take().unwrap());
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(io::Error::other("invalid plugin archive"));
    }
    Ok(())
}

fn copy_archive(source: &Path, stage: &Path) -> io::Result<()> {
    let mut listing = String::new();
    archive_stream(source, None, |output| {
        if output.take(262145).read_to_string(&mut listing)? > 262144 {
            return Err(io::Error::other("archive listing too large"));
        }
        Ok(())
    })?;
    let mut remaining = MAX_BYTES;
    for (index, name) in listing.lines().enumerate() {
        if name == "./" {
            continue;
        }
        if index >= MAX_ENTRIES {
            return Err(io::Error::other("invalid archive path"));
        }
        let relative = archive_path(name)?;
        if !name.ends_with('/') {
            archive_stream(source, Some(name), |output| {
                write_entry(&stage.join(relative), output, &mut remaining)
            })?;
        }
    }
    Ok(())
}

fn archive_path(name: &str) -> io::Result<&str> {
    let relative = name.strip_prefix("./").unwrap_or(name);
    let relative = relative.strip_suffix('/').unwrap_or(relative);
    if relative.split('/').count() > 16 || !relative.split('/').all(valid_component) {
        return Err(io::Error::other("invalid archive path"));
    }
    Ok(relative)
}

fn manifest(root: &Path) -> io::Result<(ExtensionManifest, Plugin)> {
    let path = root.join("package.json");
    let metadata = fs::symlink_metadata(&path)?;
    if !metadata.is_file() || metadata.len() > 1024 * 1024 || !fs::symlink_metadata(root)?.is_dir()
    {
        return Err(io::Error::other("invalid plugin manifest"));
    }
    let text = fs::read_to_string(path)?;
    let manifest = ExtensionManifest::parse(&text).map_err(io::Error::other)?;
    let id = &manifest.name;
    if id.len() > 64
        || id.starts_with('.')
        || !valid_component(id)
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
        || manifest.commands.is_empty()
    {
        return Err(io::Error::other("invalid plugin name or empty commands"));
    }
    let mut names = HashSet::new();
    for command in &manifest.commands {
        manifest.command_mode(command).map_err(io::Error::other)?;
        let entry = manifest
            .entry_path(root, command)
            .map_err(io::Error::other)?;
        if !names.insert(command.name.to_ascii_lowercase())
            || !fs::symlink_metadata(entry)?.is_file()
        {
            return Err(io::Error::other("duplicate command or invalid entry"));
        }
    }
    #[derive(serde::Deserialize)]
    struct Metadata {
        version: Option<String>,
    }
    let version = serde_json::from_str::<Metadata>(&text)?.version;
    if version.as_ref().is_some_and(|value| {
        value.trim().is_empty() || value.len() > 128 || value.chars().any(char::is_control)
    }) {
        return Err(io::Error::other("invalid plugin version"));
    }
    let plugin = Plugin {
        id: id.clone(),
        version,
        enabled: false,
    };
    Ok((manifest, plugin))
}

pub struct Registry<'store> {
    pub store: &'store Store,
    pub data: &'store Path,
}

impl Registry<'_> {
    fn check_conflict(&self, id: &str) -> io::Result<PathBuf> {
        let plugins = self.data.join("plugins");
        real_dir(&plugins)?;
        let target = plugins.join(id);
        if target.try_exists()?
            || target.is_symlink()
            || self
                .store
                .plugins()
                .map_err(io::Error::other)?
                .iter()
                .any(|other| other.id.eq_ignore_ascii_case(id))
        {
            return Err(io::Error::other("plugin already installed"));
        }
        Ok(target)
    }

    pub fn install(&self, source: &Path) -> io::Result<Plugin> {
        let metadata = fs::symlink_metadata(source)?;
        let source = source.canonicalize()?;
        if metadata.is_dir() {
            self.check_conflict(&manifest(&source)?.1.id)?;
        }
        let stage = unique_dir(&self.data.join("plugin-staging"))?;
        if metadata.is_dir() {
            if stage.canonicalize()?.starts_with(&source) {
                return Err(io::Error::other("source includes staging directory"));
            }
            copy_directory(&source, &stage)?;
        } else if metadata.is_file() && metadata.len() <= MAX_BYTES {
            copy_archive(&source, &stage)?;
        } else {
            return Err(io::Error::other("invalid plugin source"));
        }
        let root = if stage.join("package.json").try_exists()? {
            stage
        } else {
            let mut entries = fs::read_dir(&stage)?;
            let single = entries
                .next()
                .transpose()?
                .ok_or_else(|| io::Error::other("empty package"))?;
            if entries.next().is_some() || !single.file_type()?.is_dir() {
                return Err(io::Error::other("missing package.json"));
            }
            single.path()
        };
        let (_, plugin) = manifest(&root)?;
        let target = self.check_conflict(&plugin.id)?;
        fs::rename(&root, &target)?;
        if let Err(error) = self.store.register_plugin(&plugin) {
            fs::rename(target, root)?;
            return Err(io::Error::other(error));
        }
        Ok(plugin)
    }

    fn installed(&self, id: &str) -> io::Result<PathBuf> {
        if !valid_component(id)
            || id.starts_with('.')
            || !self
                .store
                .plugins()
                .map_err(io::Error::other)?
                .iter()
                .any(|plugin| plugin.id == id)
        {
            return Err(io::Error::other("unknown plugin"));
        }
        let plugins = self.data.join("plugins");
        real_dir(&plugins)?;
        Ok(plugins.join(id))
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> io::Result<()> {
        let root = self.installed(id)?;
        if enabled && manifest(&root)?.1.id != id {
            return Err(io::Error::other("plugin identity changed"));
        }
        self.store
            .update_plugin(id, Some(enabled))
            .map_err(io::Error::other)
    }

    pub fn uninstall(&self, id: &str) -> io::Result<()> {
        let root = self.installed(id)?;
        let storage = self.data.join("plugin-storage");
        real_dir(&storage)?;
        let file = storage.join(format!("{id}.json"));
        let archive = unique_dir(&self.data.join("plugin-archive"))?;
        let mut moved = Vec::new();
        let result = (|| {
            for (from, to) in [
                (root, archive.join("package")),
                (file, archive.join("storage.json")),
            ] {
                if from.try_exists()? || from.is_symlink() {
                    fs::rename(&from, &to)?;
                    moved.push((from, to));
                }
            }
            self.store.update_plugin(id, None).map_err(io::Error::other)
        })();
        if result.is_err() {
            for (from, to) in moved.into_iter().rev() {
                fs::rename(to, from)?;
            }
        }
        result
    }

    pub fn commands(&self) -> io::Result<Vec<Command>> {
        let mut commands = Vec::new();
        let plugins = self.data.join("plugins");
        if plugins.is_symlink() {
            return Ok(commands);
        }
        for plugin in self
            .store
            .plugins()
            .map_err(io::Error::other)?
            .into_iter()
            .filter(|plugin| plugin.enabled)
        {
            if !valid_component(&plugin.id) {
                continue;
            }
            let root = plugins.join(&plugin.id);
            let Ok((manifest, _)) = manifest(&root) else {
                continue;
            };
            if manifest.name != plugin.id {
                continue;
            }
            for command in manifest.available_commands(Platform::current()) {
                let mode = manifest.command_mode(command).map_err(io::Error::other)?;
                if mode == PluginMode::MenuBar {
                    continue;
                }
                let entry = manifest
                    .entry_path(&root, command)
                    .map_err(io::Error::other)?;
                commands.push(Command::plugin(
                    &plugin.id,
                    &command.name,
                    entry.to_string_lossy(),
                    mode,
                    command
                        .title
                        .clone()
                        .unwrap_or_else(|| command.name.clone()),
                    Some(manifest.display_title().to_owned()),
                    command.keywords.clone(),
                ));
            }
        }
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzzy::Sensitivity;
    use crate::index::{CommandIndex, UsageMap};
    use crate::storage::PluginStorage;

    const PACKAGE: &str =
        r#"{"name":"fixture","version":"1.2.3","commands":[{"name":"greet","title":"Greeting"}]}"#;

    fn fixture() -> PathBuf {
        let parent =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/c6-local-1221/fixtures");
        let root = unique_dir(&parent).unwrap();
        let source = root.join("source");
        fs::create_dir(&source).unwrap();
        fs::write(source.join("package.json"), PACKAGE).unwrap();
        fs::write(source.join("greet.js"), "module.exports = () => 42").unwrap();
        root
    }

    #[test]
    fn rejects_invalid_manifests_before_installation() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        for json in [
            "{",
            "{}",
            r#"{"name":"fixture","commands":[]}"#,
            r#"{"name":"../escape","commands":[{"name":"greet"}]}"#,
            r#"{"name":"fixture","commands":[{"name":"greet","mode":"bad"}]}"#,
            r#"{"name":"fixture","commands":[{"name":"greet"},{"name":"greet"}]}"#,
            r#"{"name":"fixture","commands":[{"name":"missing"}]}"#,
        ] {
            fs::write(root.join("source/package.json"), json).unwrap();
            assert!(registry.install(&root.join("source")).is_err());
        }
        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
        assert!(registry.uninstall("../source").is_err());
    }

    #[test]
    fn conflict_preserves_installed_files_and_enabled_state() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let source = root.join("source");
        registry.install(&source).unwrap();
        registry.set_enabled("fixture", true).unwrap();
        fs::write(source.join("greet.js"), "changed").unwrap();
        assert!(registry.install(&source).is_err());
        assert_eq!(
            fs::read_to_string(root.join("plugins/fixture/greet.js")).unwrap(),
            "module.exports = () => 42"
        );
        assert!(registry.store.plugins().unwrap()[0].enabled);
    }

    fn search(registry: &Registry<'_>) -> usize {
        let index = CommandIndex::new(registry.commands().unwrap());
        index
            .search("Greeting", Sensitivity::Medium, &UsageMap::default(), 0, 10)
            .len()
    }

    #[test]
    fn explicit_enable_persists_and_disabled_commands_leave_search() {
        let root = fixture();
        let db = root.join("fixture.db");
        {
            let registry = Registry {
                store: &Store::open(&db).unwrap(),
                data: &root,
            };
            let plugin = registry.install(&root.join("source")).unwrap();
            assert!(!plugin.enabled);
            assert_eq!(plugin.version.as_deref(), Some("1.2.3"));
            assert_eq!(search(&registry), 0);
            registry.set_enabled("fixture", true).unwrap();
        }
        let registry = Registry {
            store: &Store::open(&db).unwrap(),
            data: &root,
        };
        assert_eq!(search(&registry), 1);
        assert_eq!(registry.commands().unwrap()[0].id, "plugin:fixture/greet");
        registry.set_enabled("fixture", false).unwrap();
        assert_eq!(search(&registry), 0);
        registry.set_enabled("fixture", true).unwrap();
        assert_eq!(registry.commands().unwrap()[0].id, "plugin:fixture/greet");
    }

    #[test]
    fn uninstall_archives_package_and_storage_and_removes_commands() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        registry.install(&root.join("source")).unwrap();
        registry.set_enabled("fixture", true).unwrap();
        let storage = PluginStorage::new(root.join("plugin-storage"));
        storage.set("fixture", "key", "sample").unwrap();
        assert_eq!(search(&registry), 1);
        registry.uninstall("fixture").unwrap();
        assert_eq!(search(&registry), 0);
        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(storage.all("fixture").unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
        let archive = fs::read_dir(root.join("plugin-archive"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(archive.join("package/greet.js").is_file());
        assert!(archive.join("storage.json").is_file());
        assert!(!registry.install(&root.join("source")).unwrap().enabled);
    }

    #[test]
    fn archive_paths_stay_inside_staging() {
        for name in [
            "../x",
            "./../x",
            "folder/../../x",
            "/x",
            "C:/x",
            r"..\x",
            "dir//file",
            "x:stream",
            "NUL.js",
        ] {
            assert!(archive_path(name).is_err(), "{name}");
        }
        assert_eq!(
            archive_path("./folder/entry.js").unwrap(),
            "folder/entry.js"
        );
    }

    #[test]
    fn local_zip_with_top_level_manifest() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let archive = root.join("fixture.zip");
        assert!(tar()
            .args(["--format=zip", "-cf"])
            .arg(&archive)
            .arg("-C")
            .arg(root.join("source"))
            .args(["package.json", "greet.js"])
            .status()
            .unwrap()
            .success());
        assert!(!registry.install(&archive).unwrap().enabled);
        assert_eq!(
            fs::read_to_string(root.join("plugins/fixture/package.json")).unwrap(),
            PACKAGE
        );
    }

    #[test]
    fn local_compressed_package_with_wrapper_directory() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let archive = root.join("fixture.tar.gz");
        assert!(tar()
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&root)
            .arg("source")
            .status()
            .unwrap()
            .success());
        assert!(!registry.install(&archive).unwrap().enabled);
        registry.set_enabled("fixture", true).unwrap();
        assert_eq!(search(&registry), 1);
    }
}
