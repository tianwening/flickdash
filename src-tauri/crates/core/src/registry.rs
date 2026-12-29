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
const MAX_LISTING_BYTES: u64 = 262_144;
const MAX_DETAIL_LISTING_BYTES: u64 = 524_288;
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

fn is_hardlink(path: &Path) -> io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(fs::symlink_metadata(path)?.nlink() > 1)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(false)
    }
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
                let entry_path = item.path();
                if is_hardlink(&entry_path)? {
                    return Err(io::Error::other("links and special files are unsupported"));
                }
                write_entry(&target, File::open(entry_path)?, &mut remaining)?;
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
    flag: &str,
    member: Option<&str>,
    read: impl FnOnce(std::process::ChildStdout) -> io::Result<()>,
) -> io::Result<()> {
    let mut process = tar();
    process.arg(flag).arg(source);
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

fn read_archive_listing(source: &Path, flag: &str, limit: u64) -> io::Result<String> {
    let mut listing = String::new();
    archive_stream(source, flag, None, |output| {
        if output.take(limit + 1).read_to_string(&mut listing)? as u64 > limit {
            return Err(io::Error::other("archive listing too large"));
        }
        Ok(())
    })?;
    Ok(listing)
}

/// Reads the verbose listing, whose date column is written in the text
/// encoding of the machine. On Windows that encoding carries locale month
/// names, so the bytes are replaced rather than rejected. Only the leading
/// type character of every line is used, and the entry names are read from
/// the plain listing.
fn read_archive_details(source: &Path, flag: &str, limit: u64) -> io::Result<String> {
    let mut raw = Vec::new();
    archive_stream(source, flag, None, |output| {
        output.take(limit + 1).read_to_end(&mut raw)?;
        Ok(())
    })?;
    if raw.len() as u64 > limit {
        return Err(io::Error::other("archive listing too large"));
    }
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

fn copy_archive(source: &Path, stage: &Path) -> io::Result<()> {
    let listing = read_archive_listing(source, "-tf", MAX_LISTING_BYTES)?;
    let details = read_archive_details(source, "-tvf", MAX_DETAIL_LISTING_BYTES)?;
    let names: Vec<&str> = listing.lines().collect();
    let detail_lines: Vec<&str> = details.lines().collect();
    if names.len() != detail_lines.len() {
        return Err(io::Error::other("invalid plugin archive"));
    }
    let mut remaining = MAX_BYTES;
    let mut count = 0;
    let mut seen_files = HashSet::new();
    let mut seen_dirs = HashSet::new();
    for (name, detail) in names.into_iter().zip(detail_lines) {
        let is_dir = match detail.as_bytes().first() {
            Some(b'd') => true,
            Some(b'-') if !name.ends_with('/') => false,
            _ => return Err(io::Error::other("links and special files are unsupported")),
        };
        if name == "./" {
            continue;
        }
        count += 1;
        if count > MAX_ENTRIES {
            return Err(io::Error::other("invalid archive path"));
        }
        let relative = archive_path(name)?;
        let key = relative.to_ascii_lowercase();
        if is_dir {
            if seen_files.contains(&key) {
                return Err(io::Error::other("duplicate archive entry"));
            }
            seen_dirs.insert(key);
        } else {
            if seen_dirs.contains(&key) || !seen_files.insert(key) {
                return Err(io::Error::other("duplicate archive entry"));
            }
            archive_stream(source, "-xOf", Some(name), |output| {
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

/// A verified package may only publish the entry points and capabilities
/// the user saw in the signed index. Staging completes before database locks.
pub struct StagedPackage {
    root: PathBuf,
    manifest: ExtensionManifest,
    plugin: Plugin,
    fingerprint: String,
}

impl StagedPackage {
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }
}

fn matches_listing(
    root: &Path,
    manifest: &ExtensionManifest,
    plugin: &Plugin,
    expected: &crate::store_registry::StoreExtension,
) -> bool {
    let Ok(raw) = fs::read(root.join("package.json")) else {
        return false;
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&raw) else {
        return false;
    };
    json.get("id").is_none_or(|id| id == &expected.id)
        && plugin.id == expected.id
        && plugin.version.as_ref() == Some(&expected.version)
        && manifest.sdk.as_deref() == Some(crate::store_registry::SDK_NAME)
        && manifest.sdk == expected.sdk
        && manifest.permissions.is_some()
        && manifest.permissions == expected.permissions
        && json.get("network").is_some()
        && expected.network.as_ref() == Some(&manifest.network)
        && manifest.platforms.as_ref().is_some_and(|platforms| {
            platforms.len() == expected.platforms.len()
                && expected.platforms.iter().all(|name| {
                    platforms
                        .iter()
                        .any(|platform| platform.eq_ignore_ascii_case(name))
                })
        })
        && manifest.commands.len() == expected.commands.len()
        && manifest.commands.iter().enumerate().all(|(i, command)| {
            expected.commands.iter().any(|listed| {
                command.name == listed.name
                    && command.mode.as_deref().unwrap_or("view") == listed.mode
                    && command.title.as_deref().unwrap_or(&command.name) == listed.title
                    && listed.entry == format!("{}.js", command.name)
                    && json["commands"][i]
                        .get("entry")
                        .is_none_or(|entry| entry == &listed.entry)
            })
        })
}

/// Bounded inventory of a validated installation. Refuse links or extra files
/// when checking a previously approved Windows package.
pub fn package_fingerprint(root: &Path) -> io::Result<String> {
    use ring::digest::{Context, SHA256};
    let mut hash = Context::new(&SHA256);
    let mut remaining = MAX_BYTES;
    let mut count = 0;
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if !dir.symlink_metadata()?.is_dir() {
            return Err(io::Error::other("invalid directory"));
        }
        let mut entries = Vec::new();
        for entry in fs::read_dir(&dir)? {
            count += 1;
            if count > MAX_ENTRIES {
                return Err(io::Error::other("package too large"));
            }
            entries.push(entry?);
        }
        entries.sort_by_key(|entry| entry.file_name());
        for item in entries {
            let path = item.path();
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            let name = relative
                .to_str()
                .ok_or_else(|| io::Error::other("invalid path"))?;
            hash.update(&(name.len() as u64).to_le_bytes());
            hash.update(name.as_bytes());
            if item.file_type()?.is_dir() {
                hash.update(b"d");
                pending.push(path);
                continue;
            }
            if !item.file_type()?.is_file() || is_hardlink(&path)? {
                return Err(io::Error::other("invalid file"));
            }
            let mut bytes = Vec::new();
            File::open(path)?
                .take(remaining + 1)
                .read_to_end(&mut bytes)?;
            remaining = remaining
                .checked_sub(bytes.len() as u64)
                .ok_or_else(|| io::Error::other("package too large"))?;
            hash.update(b"f");
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(&bytes);
        }
    }
    Ok(hash
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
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

    fn stage_source(data: &Path, source: &Path) -> io::Result<PathBuf> {
        let metadata = fs::symlink_metadata(source)?;
        if !metadata.is_dir() && !(metadata.is_file() && metadata.len() <= MAX_BYTES) {
            return Err(io::Error::other("invalid plugin source"));
        }
        let source = source.canonicalize()?;
        let stage = unique_dir(&data.join("plugin-staging"))?;
        if metadata.is_dir() {
            if stage.canonicalize()?.starts_with(&source) {
                return Err(io::Error::other("source includes staging directory"));
            }
            copy_directory(&source, &stage)?;
        } else {
            copy_archive(&source, &stage)?;
        }
        if stage.join("package.json").try_exists()? {
            return Ok(stage);
        }
        let mut entries = fs::read_dir(&stage)?;
        let single = entries
            .next()
            .transpose()?
            .ok_or_else(|| io::Error::other("empty package"))?;
        if entries.next().is_some() || !single.file_type()?.is_dir() {
            return Err(io::Error::other("missing package.json"));
        }
        Ok(single.path())
    }

    fn commit_install(
        &self,
        root: PathBuf,
        manifest: &ExtensionManifest,
        plugin: Plugin,
    ) -> io::Result<Plugin> {
        let permissions = manifest.permissions.clone().unwrap_or_default();
        let target = self.check_conflict(&plugin.id)?;
        fs::rename(&root, &target)?;
        if let Err(error) = self.store.register_plugin(&plugin) {
            fs::rename(target, root)?;
            return Err(io::Error::other(error));
        }
        if let Err(error) = self
            .store
            .sync_plugin_permissions(&plugin.id, &permissions, true)
        {
            let _ = self.store.update_plugin(&plugin.id, None);
            let _ = fs::rename(target, root);
            return Err(io::Error::other(error));
        }
        Ok(plugin)
    }

    fn commit_update(
        &self,
        root: PathBuf,
        manifest: &ExtensionManifest,
        plugin: Plugin,
        existing: Plugin,
    ) -> io::Result<Plugin> {
        let permissions = manifest.permissions.clone().unwrap_or_default();
        let target = self.installed(&plugin.id)?;
        let archive = unique_dir(&self.data.join("plugin-archive"))?;
        let backup = archive.join("package");
        fs::rename(&target, &backup)?;
        if let Err(error) = fs::rename(&root, &target) {
            let _ = fs::rename(&backup, &target);
            return Err(error);
        }
        if let Err(error) = self
            .store
            .set_plugin_version(&plugin.id, plugin.version.as_deref())
        {
            let _ = fs::rename(&target, &root);
            let _ = fs::rename(&backup, &target);
            return Err(io::Error::other(error));
        }
        if let Err(error) = self
            .store
            .sync_plugin_permissions(&plugin.id, &permissions, false)
        {
            let _ = self
                .store
                .set_plugin_version(&plugin.id, existing.version.as_deref());
            let _ = fs::rename(&target, &root);
            let _ = fs::rename(&backup, &target);
            return Err(io::Error::other(error));
        }
        Ok(Plugin {
            id: plugin.id,
            version: plugin.version,
            enabled: existing.enabled,
        })
    }

    fn installed_plugin(&self, id: &str) -> io::Result<Option<Plugin>> {
        Ok(self
            .store
            .plugins()
            .map_err(io::Error::other)?
            .into_iter()
            .find(|plugin| plugin.id == id))
    }

    pub fn stage_verified(
        data: &Path,
        source: &Path,
        expected: &crate::store_registry::StoreExtension,
    ) -> io::Result<StagedPackage> {
        let root = Self::stage_source(data, source)?;
        let (manifest, plugin) = manifest(&root)?;
        if !matches_listing(&root, &manifest, &plugin, expected) {
            return Err(io::Error::other("error.store.package_mismatch"));
        }
        let fingerprint = package_fingerprint(&root)?;
        Ok(StagedPackage {
            root,
            manifest,
            plugin,
            fingerprint,
        })
    }

    pub fn commit_verified(&self, package: StagedPackage) -> io::Result<Plugin> {
        let StagedPackage {
            root,
            manifest,
            plugin,
            fingerprint,
        } = package;
        if fingerprint != package_fingerprint(&root)? {
            return Err(io::Error::other("error.store.package_mismatch"));
        }
        match self.installed_plugin(&plugin.id)? {
            Some(existing) => self.commit_update(root, &manifest, plugin, existing),
            None => self.commit_install(root, &manifest, plugin),
        }
    }

    pub fn install(&self, source: &Path) -> io::Result<Plugin> {
        let root = Self::stage_source(self.data, source)?;
        let (manifest, plugin) = manifest(&root)?;
        self.commit_install(root, &manifest, plugin)
    }

    /// Installs a new extension or atomically replaces an older installed
    /// version. Existing grants (including revoked ones) are preserved; newly
    /// added permissions start denied until the user confirms them.
    pub fn install_or_update(&self, source: &Path) -> io::Result<Plugin> {
        let root = Self::stage_source(self.data, source)?;
        let (manifest, plugin) = manifest(&root)?;
        match self.installed_plugin(&plugin.id)? {
            Some(existing) => self.commit_update(root, &manifest, plugin, existing),
            None => self.commit_install(root, &manifest, plugin),
        }
    }

    pub fn update(&self, source: &Path) -> io::Result<Plugin> {
        let root = Self::stage_source(self.data, source)?;
        let (manifest, plugin) = manifest(&root)?;
        let existing = self
            .installed_plugin(&plugin.id)?
            .ok_or_else(|| io::Error::other("plugin is not installed"))?;
        self.commit_update(root, &manifest, plugin, existing)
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
        } else {
            self.store
                .remove_plugin_permissions(id)
                .map_err(io::Error::other)?;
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
    fn verified_install_binds_identity_permissions_network_and_entries_before_commit() {
        use serde_json::json;
        let root = fixture();
        let source = root.join("source");
        let manifest = json!({"name":"fixture","id":"fixture","version":"1.2.3","sdk":"@flickdash/api",
          "permissions":[],"network":[],"platforms":["macOS","Windows"],
          "commands":[{"name":"greet","title":"Greeting"}]});
        let expected = serde_json::from_value::<crate::store_registry::StoreExtension>(json!({
            "name":"Fixture","id":"fixture","description":"fixture","author":"test","categories":[],"license":"MIT",
            "version":"1.2.3","sdk":"@flickdash/api","permissions":[],"network":[],"platforms":["macOS","Windows"],
            "archiveUrl":"https://github.com/test/test.zip","sizeBytes":12,"sha256":"0".repeat(64),
            "commands":[{"name":"greet","title":"Greeting","entry":"greet.js","mode":"view"}]
        })).unwrap();
        let store = Store::open_in_memory().unwrap();
        let registry = Registry {
            store: &store,
            data: &root,
        };
        for (field, value) in [
            ("name", json!("other")),
            ("id", json!("other")),
            ("version", json!("2.0.0")),
            ("permissions", json!(["storage"])),
            ("network", json!(["test.example"])),
            ("platforms", json!(["Windows"])),
            (
                "commands",
                json!([{"name":"greet","title":"Greeting","entry":"other.js"}]),
            ),
            (
                "commands",
                json!([{"name":"greet","title":"Greeting","mode":"no-view"}]),
            ),
        ] {
            let mut updated = manifest.clone();
            updated[field] = value;
            fs::write(source.join("package.json"), updated.to_string()).unwrap();
            assert!(
                Registry::stage_verified(&root, &source, &expected).is_err(),
                "{field}"
            );
            assert!(store.plugins().unwrap().is_empty());
        }
        fs::write(source.join("package.json"), manifest.to_string()).unwrap();
        let staged = Registry::stage_verified(&root, &source, &expected).unwrap();
        fs::write(staged.root.join("greet.js"), "changed").unwrap();
        assert!(registry.commit_verified(staged).is_err());
        assert!(store.plugins().unwrap().is_empty());
        let staged = Registry::stage_verified(&root, &source, &expected).unwrap();
        let installed = registry.commit_verified(staged).unwrap();
        assert!(!installed.enabled);
        let installed_root = root.join("plugins/fixture");
        let fingerprint = package_fingerprint(&installed_root).unwrap();
        fs::write(installed_root.join("greet.js"), "module.exports = () => 2").unwrap();
        assert_ne!(package_fingerprint(&installed_root).unwrap(), fingerprint);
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

    fn tar_entry(archive: &mut Vec<u8>, name: &str, typeflag: u8, body: &[u8]) {
        let mut header = [0u8; 512];
        let name_bytes = name.as_bytes();
        header[..name_bytes.len()].copy_from_slice(name_bytes);
        header[100..108].copy_from_slice(if typeflag == b'5' {
            b"0000755\0"
        } else {
            b"0000644\0"
        });
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_field = format!("{:011o}\0", body.len());
        header[124..136].copy_from_slice(size_field.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = typeflag;
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let checksum: u32 = header.iter().map(|byte| *byte as u32).sum();
        let checksum_field = format!("{checksum:06o}\0 ");
        header[148..156].copy_from_slice(checksum_field.as_bytes());
        archive.extend_from_slice(&header);
        if !body.is_empty() {
            archive.extend_from_slice(body);
            let remainder = body.len() % 512;
            if remainder != 0 {
                archive.resize(archive.len() + (512 - remainder), 0);
            }
        }
    }

    fn build_tar(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut archive = Vec::new();
        for (name, typeflag, body) in entries {
            tar_entry(&mut archive, name, *typeflag, body);
        }
        archive.resize(archive.len() + 1024, 0);
        archive
    }

    type TarEntry<'a> = (&'a str, u8, &'a [u8]);

    fn manifest_with_id_and_version(id: &str, version: &str, title: &str) -> String {
        format!(
            r#"{{"name":"{id}","version":"{version}","commands":[{{"name":"greet","title":"{title}"}}]}}"#
        )
    }

    #[test]
    fn archive_path_depth_and_component_boundaries() {
        let deep_16 = (0..15)
            .map(|level| format!("d{level}"))
            .chain(std::iter::once("file.js".to_owned()))
            .collect::<Vec<_>>()
            .join("/");
        let deep_17 = format!("extra/{deep_16}");
        assert_eq!(archive_path(&deep_16).unwrap(), deep_16);
        assert!(archive_path(&deep_17).is_err());
        for bad in [
            r"dir\file.js",
            "dir/file.",
            "dir/file ",
            "dir/CON",
            "dir/LPT1.js",
            "dir/./file.js",
            "dir/a\0b.js",
            "",
            ".",
        ] {
            assert!(archive_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_traversal_entries_in_tar_archive() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        for evil in [
            "../escape.js",
            "./../escape.js",
            "sub/../../escape.js",
            "/etc/escape.js",
            r"sub\..\escape.js",
        ] {
            let archive = root.join(format!("evil-{}.tar", NEXT.fetch_add(1, Ordering::Relaxed)));
            let bytes = build_tar(&[
                ("package.json", b'0', PACKAGE.as_bytes()),
                ("greet.js", b'0', b"module.exports = () => 1"),
                (evil, b'0', b"boom"),
            ]);
            fs::write(&archive, bytes).unwrap();
            assert!(registry.install(&archive).is_err(), "{evil}");
        }
        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
        assert!(!root.join("escape.js").exists());
        assert_eq!(search(&registry), 0);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_and_hardlinks_in_directory_source() {
        use std::os::unix::fs::symlink;

        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let outside = root.join("outside.txt");
        fs::write(&outside, "secret").unwrap();

        let source_symlink = root.join("source-symlink");
        symlink(root.join("source"), &source_symlink).unwrap();
        assert!(registry.install(&source_symlink).is_err());
        assert!(!root.join("plugin-staging").exists());

        let sym_file = root.join("source/sym.js");
        symlink(&outside, &sym_file).unwrap();
        assert!(registry.install(&root.join("source")).is_err());
        fs::remove_file(&sym_file).unwrap();

        let sym_dir = root.join("source/symdir");
        symlink(&root, &sym_dir).unwrap();
        assert!(registry.install(&root.join("source")).is_err());
        fs::remove_file(&sym_dir).unwrap();

        let hard_file = root.join("source/hard.js");
        fs::hard_link(&outside, &hard_file).unwrap();
        assert!(registry.install(&root.join("source")).is_err());
        fs::remove_file(&hard_file).unwrap();

        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlinks_hardlinks_and_special_entries_in_archives() {
        use std::os::unix::fs::symlink;

        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let outside = root.join("outside.txt");
        fs::write(&outside, "secret").unwrap();

        let sym_source = root.join("sym-src");
        fs::create_dir(&sym_source).unwrap();
        fs::write(sym_source.join("package.json"), PACKAGE).unwrap();
        fs::write(sym_source.join("greet.js"), "ok").unwrap();
        symlink(&outside, sym_source.join("leak.js")).unwrap();

        let tar_sym = root.join("sym.tar.gz");
        assert!(tar()
            .arg("-czf")
            .arg(&tar_sym)
            .arg("-C")
            .arg(&sym_source)
            .args(["package.json", "greet.js", "leak.js"])
            .status()
            .unwrap()
            .success());
        assert!(registry.install(&tar_sym).is_err());

        let zip_sym = root.join("sym.zip");
        assert!(tar()
            .args(["--format=zip", "-cf"])
            .arg(&zip_sym)
            .arg("-C")
            .arg(&sym_source)
            .args(["package.json", "greet.js", "leak.js"])
            .status()
            .unwrap()
            .success());
        assert!(registry.install(&zip_sym).is_err());

        let hard_source = root.join("hard-src");
        fs::create_dir(&hard_source).unwrap();
        fs::write(hard_source.join("package.json"), PACKAGE).unwrap();
        fs::write(hard_source.join("greet.js"), "ok").unwrap();
        fs::hard_link(hard_source.join("greet.js"), hard_source.join("alias.js")).unwrap();
        let tar_hard = root.join("hard.tar.gz");
        assert!(tar()
            .arg("-czf")
            .arg(&tar_hard)
            .arg("-C")
            .arg(&hard_source)
            .args(["package.json", "greet.js", "alias.js"])
            .status()
            .unwrap()
            .success());
        assert!(registry.install(&tar_hard).is_err());

        let fifo_tar = root.join("fifo.tar");
        let fifo_bytes = build_tar(&[
            ("package.json", b'0', PACKAGE.as_bytes()),
            ("greet.js", b'0', b"ok"),
            ("pipe", b'6', b""),
        ]);
        fs::write(&fifo_tar, fifo_bytes).unwrap();
        assert!(registry.install(&fifo_tar).is_err());

        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
    }

    #[cfg(unix)]
    #[test]
    fn commands_ignores_symlinked_plugins_directory() {
        use std::os::unix::fs::symlink;

        let root = fixture();
        let real_data = root.join("data");
        let fake_plugins = root.join("fake-plugins");
        fs::create_dir(&real_data).unwrap();
        fs::create_dir(&fake_plugins).unwrap();
        let store = Store::open_in_memory().unwrap();
        store
            .register_plugin(&Plugin {
                id: "fixture".into(),
                version: Some("1.0.0".into()),
                enabled: true,
            })
            .unwrap();
        symlink(&fake_plugins, real_data.join("plugins")).unwrap();
        let registry = Registry {
            store: &store,
            data: &real_data,
        };
        assert!(registry.commands().unwrap().is_empty());
    }

    #[test]
    fn rejects_duplicate_and_colliding_archive_entries() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let cases: Vec<(&str, Vec<TarEntry<'_>>)> = vec![
            (
                "exact-dup.tar",
                vec![
                    ("package.json", b'0', PACKAGE.as_bytes()),
                    ("greet.js", b'0', b"first"),
                    ("greet.js", b'0', b"second"),
                ],
            ),
            (
                "normalized-dup.tar",
                vec![
                    ("package.json", b'0', PACKAGE.as_bytes()),
                    ("./greet.js", b'0', b"first"),
                    ("greet.js", b'0', b"second"),
                ],
            ),
            (
                "case-dup.tar",
                vec![
                    ("package.json", b'0', PACKAGE.as_bytes()),
                    ("Greet.js", b'0', b"first"),
                    ("greet.js", b'0', b"second"),
                ],
            ),
            (
                "dir-then-file.tar",
                vec![
                    ("package.json", b'0', PACKAGE.as_bytes()),
                    ("greet.js", b'0', b"ok"),
                    ("asset/", b'5', b""),
                    ("asset", b'0', b"collision"),
                ],
            ),
            (
                "file-then-dir.tar",
                vec![
                    ("package.json", b'0', PACKAGE.as_bytes()),
                    ("greet.js", b'0', b"ok"),
                    ("asset", b'0', b"collision"),
                    ("asset/", b'5', b""),
                ],
            ),
        ];
        for (filename, entries) in cases {
            let archive = root.join(filename);
            fs::write(&archive, build_tar(&entries)).unwrap();
            assert!(registry.install(&archive).is_err(), "{filename}");
        }
        assert!(registry.store.plugins().unwrap().is_empty());
        assert!(!root.join("plugins/fixture").exists());
    }

    #[test]
    fn enforces_write_entry_byte_limit_and_oversized_source_rejection() {
        let root = fixture();
        let mut remaining = 10;
        write_entry(&root.join("ok1.bin"), &b"12345"[..], &mut remaining).unwrap();
        assert_eq!(remaining, 5);
        write_entry(&root.join("ok2.bin"), &b"67890"[..], &mut remaining).unwrap();
        assert_eq!(remaining, 0);
        assert!(write_entry(&root.join("over.bin"), &b"x"[..], &mut remaining).is_err());

        let mut single_remaining = 8;
        assert!(write_entry(
            &root.join("too-big.bin"),
            &b"123456789"[..],
            &mut single_remaining
        )
        .is_err());

        let sparse = root.join("oversized.tar.gz");
        let file = File::create(&sparse).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        assert!(registry.install(&sparse).is_err());
        assert!(!root.join("plugin-staging").exists());
    }

    #[test]
    fn enforces_entry_count_and_depth_limits_for_directory_and_archive() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };

        let max_dir = root.join("dir-512");
        fs::create_dir(&max_dir).unwrap();
        fs::write(
            max_dir.join("package.json"),
            manifest_with_id_and_version("cap-ok", "1.0.0", "CapOk"),
        )
        .unwrap();
        fs::write(max_dir.join("greet.js"), "ok").unwrap();
        for index in 0..(MAX_ENTRIES - 2) {
            fs::write(max_dir.join(format!("f{index}.txt")), "x").unwrap();
        }
        assert_eq!(registry.install(&max_dir).unwrap().id, "cap-ok");

        fs::write(max_dir.join("overflow.txt"), "x").unwrap();
        fs::write(
            max_dir.join("package.json"),
            manifest_with_id_and_version("cap-over", "1.0.0", "CapOver"),
        )
        .unwrap();
        assert!(registry.install(&max_dir).is_err());
        assert!(!root.join("plugins/cap-over").exists());

        let deep_ok = root.join("deep-ok");
        fs::create_dir(&deep_ok).unwrap();
        fs::write(
            deep_ok.join("package.json"),
            manifest_with_id_and_version("deep-ok", "1.0.0", "DeepOk"),
        )
        .unwrap();
        fs::write(deep_ok.join("greet.js"), "ok").unwrap();
        let mut nested = deep_ok.clone();
        for level in 0..15 {
            nested = nested.join(format!("d{level}"));
        }
        fs::create_dir_all(&nested).unwrap();
        fs::write(nested.join("leaf.js"), "ok").unwrap();
        assert_eq!(registry.install(&deep_ok).unwrap().id, "deep-ok");

        let extra_dir = nested.join("d15");
        fs::create_dir(&extra_dir).unwrap();
        fs::write(extra_dir.join("too-deep.js"), "no").unwrap();
        fs::write(
            deep_ok.join("package.json"),
            manifest_with_id_and_version("deep-over", "1.0.0", "DeepOver"),
        )
        .unwrap();
        assert!(registry.install(&deep_ok).is_err());
        assert!(!root.join("plugins/deep-over").exists());

        let archive_ok = root.join("cap-ok.tar");
        let mut entries_data = vec![
            ("./".to_owned(), b'5', Vec::new()),
            (
                "package.json".to_owned(),
                b'0',
                manifest_with_id_and_version("arc-ok", "1.0.0", "ArcOk").into_bytes(),
            ),
            ("greet.js".to_owned(), b'0', b"ok".to_vec()),
        ];
        for index in 0..(MAX_ENTRIES - 2) {
            entries_data.push((format!("f{index}.txt"), b'0', b"x".to_vec()));
        }
        let borrowed: Vec<(&str, u8, &[u8])> = entries_data
            .iter()
            .map(|(name, kind, body)| (name.as_str(), *kind, body.as_slice()))
            .collect();
        fs::write(&archive_ok, build_tar(&borrowed)).unwrap();
        assert_eq!(registry.install(&archive_ok).unwrap().id, "arc-ok");

        let archive_over = root.join("cap-over.tar");
        entries_data[1].2 =
            manifest_with_id_and_version("arc-over", "1.0.0", "ArcOver").into_bytes();
        entries_data.push(("overflow.txt".to_owned(), b'0', b"x".to_vec()));
        let borrowed_over: Vec<(&str, u8, &[u8])> = entries_data
            .iter()
            .map(|(name, kind, body)| (name.as_str(), *kind, body.as_slice()))
            .collect();
        fs::write(&archive_over, build_tar(&borrowed_over)).unwrap();
        assert!(registry.install(&archive_over).is_err());
        assert!(!root.join("plugins/arc-over").exists());
    }

    #[test]
    fn rolls_back_files_when_store_registration_fails() {
        let root = fixture();
        let db = root.join("rollback.db");
        let store = Store::open(&db).unwrap();
        let raw = rusqlite::Connection::open(&db).unwrap();
        raw.execute_batch(
            "CREATE TRIGGER fail_plugin_insert BEFORE INSERT ON plugins \
             BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        )
        .unwrap();
        let registry = Registry {
            store: &store,
            data: &root,
        };
        assert!(registry.install(&root.join("source")).is_err());
        assert!(!root.join("plugins/fixture").exists());
        assert!(registry.store.plugins().unwrap().is_empty());
        assert_eq!(search(&registry), 0);
    }

    #[test]
    fn reinstall_upgrade_and_archive_isolation_preserve_other_plugins() {
        let root = fixture();
        let registry = Registry {
            store: &Store::open_in_memory().unwrap(),
            data: &root,
        };
        let source_v1 = root.join("source");
        let source_v2 = root.join("source-v2");
        fs::create_dir(&source_v2).unwrap();
        fs::write(
            source_v2.join("package.json"),
            manifest_with_id_and_version("fixture", "2.0.0", "Greeting"),
        )
        .unwrap();
        fs::write(source_v2.join("greet.js"), "v2").unwrap();

        let source_other = root.join("source-other");
        fs::create_dir(&source_other).unwrap();
        fs::write(
            source_other.join("package.json"),
            manifest_with_id_and_version("other", "1.0.0", "OtherCmd"),
        )
        .unwrap();
        fs::write(source_other.join("greet.js"), "other").unwrap();

        registry.install(&source_v1).unwrap();
        registry.set_enabled("fixture", true).unwrap();
        registry.install(&source_other).unwrap();
        registry.set_enabled("other", true).unwrap();

        let storage = PluginStorage::new(root.join("plugin-storage"));
        storage.set("fixture", "ver", "v1").unwrap();
        storage.set("other", "keep", "alive").unwrap();

        assert!(registry.install(&source_v2).is_err());
        let case_conflict = root.join("source-upper");
        fs::create_dir(&case_conflict).unwrap();
        fs::write(
            case_conflict.join("package.json"),
            manifest_with_id_and_version("FIXTURE", "2.0.0", "Greeting"),
        )
        .unwrap();
        fs::write(case_conflict.join("greet.js"), "upper").unwrap();
        assert!(registry.install(&case_conflict).is_err());
        assert_eq!(
            fs::read_to_string(root.join("plugins/fixture/greet.js")).unwrap(),
            "module.exports = () => 42"
        );
        assert_eq!(
            storage.get("fixture", "ver").unwrap().as_deref(),
            Some("v1")
        );

        registry.uninstall("fixture").unwrap();
        assert_eq!(
            storage.get("other", "keep").unwrap().as_deref(),
            Some("alive")
        );
        assert_eq!(
            fs::read_to_string(root.join("plugins/other/greet.js")).unwrap(),
            "other"
        );
        assert_eq!(registry.commands().unwrap()[0].id, "plugin:other/greet");

        let installed_v2 = registry.install(&source_v2).unwrap();
        assert!(!installed_v2.enabled);
        assert_eq!(installed_v2.version.as_deref(), Some("2.0.0"));
        assert!(storage.all("fixture").unwrap().is_empty());
        storage.set("fixture", "ver", "v2").unwrap();
        registry.uninstall("fixture").unwrap();

        let mut archives: Vec<PathBuf> = fs::read_dir(root.join("plugin-archive"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        archives.sort();
        assert_eq!(archives.len(), 2);
        assert_ne!(archives[0], archives[1]);
        assert!(archives[0].join("package/greet.js").is_file());
        assert!(archives[1].join("package/greet.js").is_file());
        let mut versions: Vec<String> = archives
            .iter()
            .map(|dir| {
                let text = fs::read_to_string(dir.join("storage.json")).unwrap();
                serde_json::from_str::<serde_json::Value>(&text).unwrap()["ver"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        versions.sort();
        assert_eq!(versions, vec!["v1".to_owned(), "v2".to_owned()]);
        assert_eq!(
            storage.get("other", "keep").unwrap().as_deref(),
            Some("alive")
        );

        let reinstalled_same = registry.install(&source_v2).unwrap();
        assert!(!reinstalled_same.enabled);
        assert_eq!(reinstalled_same.version.as_deref(), Some("2.0.0"));
    }

    #[test]
    fn install_or_update_preserves_grants_enabled_state_and_rolls_back_failures() {
        let root = fixture();
        let db = root.join("update.db");
        let store = Store::open(&db).expect("store");
        let registry = Registry {
            store: &store,
            data: &root,
        };
        let source_v1 = root.join("source");
        fs::write(
            source_v1.join("package.json"),
            r#"{"name":"fixture","version":"1.0.0","sdk":"@flickdash/api","permissions":["storage","clipboard.write"],"network":[],"commands":[{"name":"greet","title":"Greeting"}]}"#,
        )
        .unwrap();
        fs::write(source_v1.join("greet.js"), "v1").unwrap();
        registry.install(&source_v1).unwrap();
        assert!(store
            .set_plugin_permission("fixture", "clipboard.write", false)
            .unwrap());
        assert!(store
            .plugin_permission_allowed("fixture", "storage")
            .unwrap()
            .unwrap());
        registry.set_enabled("fixture", true).unwrap();
        let storage = PluginStorage::new(root.join("plugin-storage"));
        storage.set("fixture", "ver", "v1").unwrap();

        let source_v2 = root.join("source-v2");
        fs::create_dir(&source_v2).unwrap();
        fs::write(
            source_v2.join("package.json"),
            r#"{"name":"fixture","version":"2.0.0","sdk":"@flickdash/api","permissions":["storage","clipboard.write","selection.read","network"],"network":["api.example.test"],"commands":[{"name":"greet","title":"Greeting"}]}"#,
        )
        .unwrap();
        fs::write(source_v2.join("greet.js"), "v2").unwrap();

        let updated = registry.install_or_update(&source_v2).unwrap();
        assert_eq!(updated.version.as_deref(), Some("2.0.0"));
        assert!(updated.enabled);
        assert_eq!(
            fs::read_to_string(root.join("plugins/fixture/greet.js")).unwrap(),
            "v2"
        );
        assert_eq!(
            storage.get("fixture", "ver").unwrap().as_deref(),
            Some("v1")
        );
        assert_eq!(
            store
                .plugin_permission_allowed("fixture", "storage")
                .unwrap(),
            Some(true)
        );
        assert_eq!(
            store
                .plugin_permission_allowed("fixture", "clipboard.write")
                .unwrap(),
            Some(false),
            "a revoked permission must stay revoked across an update"
        );
        assert_eq!(
            store
                .plugin_permission_allowed("fixture", "selection.read")
                .unwrap(),
            Some(false),
            "a newly added permission requires confirmation"
        );
        assert_eq!(
            store
                .plugin_permission_allowed("fixture", "network")
                .unwrap(),
            Some(false)
        );

        let raw = rusqlite::Connection::open(&db).unwrap();
        raw.execute_batch(
            "CREATE TRIGGER fail_permission_insert BEFORE INSERT ON plugin_permissions \
             WHEN NEW.permission = 'secrets' \
             BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
        )
        .unwrap();
        let source_v3 = root.join("source-v3");
        fs::create_dir(&source_v3).unwrap();
        fs::write(
            source_v3.join("package.json"),
            r#"{"name":"fixture","version":"3.0.0","sdk":"@flickdash/api","permissions":["storage","secrets"],"network":[],"commands":[{"name":"greet","title":"Greeting"}]}"#,
        )
        .unwrap();
        fs::write(source_v3.join("greet.js"), "v3").unwrap();
        assert!(registry.install_or_update(&source_v3).is_err());
        assert_eq!(
            fs::read_to_string(root.join("plugins/fixture/greet.js")).unwrap(),
            "v2",
            "a failed permission sync must restore the previous package"
        );
        let plugins = store.plugins().unwrap();
        assert_eq!(plugins[0].version.as_deref(), Some("2.0.0"));
        assert!(plugins[0].enabled);
    }
}
