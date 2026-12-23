use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("invalid extension name: {0}")]
    InvalidExtension(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    /// The key is empty, blank or contains control characters. Nothing is
    /// written, so the stored data stays as it was.
    #[error("error.storage.invalid_key")]
    InvalidKey,
    /// The key is longer than the host accepts.
    #[error("error.storage.key_too_long: size={size}, limit={limit}")]
    KeyTooLong { size: usize, limit: usize },
    /// A single value is larger than the host accepts.
    #[error("error.storage.value_too_large: size={size}, limit={limit}")]
    ValueTooLarge { size: usize, limit: usize },
    /// The extension already holds as many entries as allowed. Updating an
    /// existing key is still possible, only new keys are refused.
    #[error("error.storage.too_many_entries: count={count}, limit={limit}")]
    TooManyEntries { count: usize, limit: usize },
    /// All values of one extension together are larger than allowed.
    #[error("error.storage.quota_exceeded: size={size}, limit={limit}")]
    QuotaExceeded { size: usize, limit: usize },
}

/// The longest accepted key, in bytes. It matches `capabilities::MAX_KEY`,
/// so the plugin host and the storage agree on one limit.
pub const MAX_KEY_BYTES: usize = 256;
/// The largest accepted value, in bytes. It matches
/// `capabilities::MAX_CLIPBOARD`, the biggest payload a plugin may hand over.
pub const MAX_VALUE_BYTES: usize = 1_000_000;
/// How many entries one extension may keep. A launcher preference store does
/// not need more, and the bound keeps the read-modify-write cycle small.
pub const MAX_ENTRIES: usize = 512;
/// The serialized size of one extension file (4 MiB). It is a few times the
/// largest single value, so a handful of big values fits but an extension
/// cannot grow without bound.
pub const MAX_TOTAL_BYTES: usize = 4 * 1024 * 1024;

/// Counts the temporary files of this process so two writes can never pick
/// the same name.
static TEMPORARY_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct PluginStorage {
    root: PathBuf,
}

fn validate_extension(extension: &str) -> Result<(), StorageError> {
    let valid = !extension.is_empty()
        && extension.len() <= 64
        && extension.chars().all(|value| {
            value.is_ascii_alphanumeric() || value == '-' || value == '_' || value == '.'
        });
    if valid && !extension.starts_with('.') {
        Ok(())
    } else {
        Err(StorageError::InvalidExtension(extension.to_string()))
    }
}

/// Checks the character set and the length of a key.
///
/// Keys end up as JSON object keys in a file of the data directory, so
/// control characters are refused entirely (the interface could not show
/// them) and a blank key is refused because it could never be read back.
fn validate_key(key: &str) -> Result<(), StorageError> {
    if key.trim().is_empty() {
        return Err(StorageError::InvalidKey);
    }
    if key.chars().any(|value| value.is_control()) {
        return Err(StorageError::InvalidKey);
    }
    if key.len() > MAX_KEY_BYTES {
        return Err(StorageError::KeyTooLong {
            size: key.len(),
            limit: MAX_KEY_BYTES,
        });
    }
    Ok(())
}

/// Checks the size of a value. The content itself is opaque to the host.
fn validate_value(value: &str) -> Result<(), StorageError> {
    if value.len() > MAX_VALUE_BYTES {
        return Err(StorageError::ValueTooLarge {
            size: value.len(),
            limit: MAX_VALUE_BYTES,
        });
    }
    Ok(())
}

/// Writes `bytes` to `target` by way of a temporary file.
///
/// The temporary file lives next to the target, so the final `rename` stays
/// inside one directory and is atomic on both macOS and Windows. When
/// anything fails the temporary file is removed and the target is left
/// exactly as it was.
fn write_atomic(temporary: &Path, target: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let written = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(temporary)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        std::fs::rename(temporary, target)
    })();
    match written {
        Ok(()) => Ok(()),
        Err(error) => {
            // One explicit path, and only the file this call created.
            let _ = std::fs::remove_file(temporary);
            Err(StorageError::Io(error))
        }
    }
}

impl PluginStorage {
    pub fn new(root: impl AsRef<Path>) -> Self {
        PluginStorage {
            root: root.as_ref().to_path_buf(),
        }
    }

    fn path_for(&self, extension: &str) -> Result<PathBuf, StorageError> {
        validate_extension(extension)?;
        Ok(self.root.join(format!("{extension}.json")))
    }

    /// A name for the temporary file of one write. It is derived from the
    /// extension so it can never collide with a stored `<extension>.json`.
    fn temporary_for(&self, extension: &str) -> PathBuf {
        let counter = TEMPORARY_COUNTER.fetch_add(1, Ordering::Relaxed);
        self.root.join(format!(
            "{extension}.json.{}.{counter}.tmp",
            std::process::id()
        ))
    }

    fn read(&self, extension: &str) -> Result<BTreeMap<String, String>, StorageError> {
        let path = self.path_for(extension)?;
        match std::fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(StorageError::Io(error)),
        }
    }

    fn write(
        &self,
        extension: &str,
        values: &BTreeMap<String, String>,
    ) -> Result<(), StorageError> {
        let bytes = serde_json::to_vec(values)?;
        self.write_bytes(extension, &bytes)
    }

    /// Serializes nothing, it only puts prepared bytes on disk atomically.
    fn write_bytes(&self, extension: &str, bytes: &[u8]) -> Result<(), StorageError> {
        let path = self.path_for(extension)?;
        std::fs::create_dir_all(&self.root)?;
        let temporary = self.temporary_for(extension);
        write_atomic(&temporary, &path, bytes)
    }

    pub fn get(&self, extension: &str, key: &str) -> Result<Option<String>, StorageError> {
        validate_key(key)?;
        Ok(self.read(extension)?.get(key).cloned())
    }

    pub fn set(&self, extension: &str, key: &str, value: &str) -> Result<(), StorageError> {
        validate_key(key)?;
        validate_value(value)?;
        let mut values = self.read(extension)?;
        if !values.contains_key(key) && values.len() >= MAX_ENTRIES {
            return Err(StorageError::TooManyEntries {
                count: values.len(),
                limit: MAX_ENTRIES,
            });
        }
        values.insert(key.to_string(), value.to_string());
        // The quota is checked on the bytes that would land on disk, before
        // any file is touched, so a refusal cannot damage the stored data.
        let bytes = serde_json::to_vec(&values)?;
        if bytes.len() > MAX_TOTAL_BYTES {
            return Err(StorageError::QuotaExceeded {
                size: bytes.len(),
                limit: MAX_TOTAL_BYTES,
            });
        }
        self.write_bytes(extension, &bytes)
    }

    pub fn remove(&self, extension: &str, key: &str) -> Result<Option<String>, StorageError> {
        validate_key(key)?;
        let mut values = self.read(extension)?;
        let previous = values.remove(key);
        self.write(extension, &values)?;
        Ok(previous)
    }

    pub fn all(&self, extension: &str) -> Result<BTreeMap<String, String>, StorageError> {
        self.read(extension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file name in the storage root, sorted. Used to assert that no
    /// temporary file is left behind.
    fn names_in(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root)
            .expect("read dir")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn round_trips_values_per_extension() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        assert_eq!(storage.get("hello", "token").expect("get"), None);
        storage.set("hello", "token", "abc").expect("set");
        storage.set("hello", "count", "1").expect("set");
        storage.set("other", "token", "xyz").expect("set");
        assert_eq!(
            storage.get("hello", "token").expect("get"),
            Some("abc".into())
        );
        assert_eq!(
            storage.get("other", "token").expect("get"),
            Some("xyz".into())
        );
        assert_eq!(storage.all("hello").expect("all").len(), 2);
        assert_eq!(
            storage.remove("hello", "token").expect("remove"),
            Some("abc".into())
        );
        assert_eq!(storage.get("hello", "token").expect("get"), None);
    }

    #[test]
    fn rejects_traversal_in_extension_names() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        assert!(matches!(
            storage.get("../escape", "key"),
            Err(StorageError::InvalidExtension(_))
        ));
        assert!(matches!(
            storage.get(".hidden", "key"),
            Err(StorageError::InvalidExtension(_))
        ));
    }

    #[test]
    fn rejects_keys_that_are_blank_malformed_or_too_long() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        storage.set("hello", "token", "abc").expect("set");

        assert!(matches!(
            storage.set("hello", "", "x"),
            Err(StorageError::InvalidKey)
        ));
        assert!(matches!(
            storage.set("hello", "   ", "x"),
            Err(StorageError::InvalidKey)
        ));
        assert!(matches!(
            storage.set("hello", "line\nbreak", "x"),
            Err(StorageError::InvalidKey)
        ));
        let long = "k".repeat(MAX_KEY_BYTES + 1);
        assert!(matches!(
            storage.set("hello", &long, "x"),
            Err(StorageError::KeyTooLong {
                limit: MAX_KEY_BYTES,
                ..
            })
        ));
        assert!(matches!(
            storage.get("hello", &long),
            Err(StorageError::KeyTooLong { .. })
        ));
        assert!(matches!(
            storage.remove("hello", &long),
            Err(StorageError::KeyTooLong { .. })
        ));

        // A key of exactly the limit is still accepted.
        let exact = "k".repeat(MAX_KEY_BYTES);
        storage.set("hello", &exact, "ok").expect("boundary set");
        assert_eq!(
            storage.get("hello", &exact).expect("get"),
            Some("ok".into())
        );

        // The refused writes changed nothing.
        let values = storage.all("hello").expect("all");
        assert_eq!(values.len(), 2);
        assert_eq!(values.get("token").map(String::as_str), Some("abc"));
        assert_eq!(names_in(directory.path()), vec!["hello.json".to_string()]);
    }

    #[test]
    fn rejects_values_that_are_too_large_and_keeps_the_old_data() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        storage.set("hello", "token", "small").expect("set");

        let too_large = "v".repeat(MAX_VALUE_BYTES + 1);
        assert!(matches!(
            storage.set("hello", "token", &too_large),
            Err(StorageError::ValueTooLarge {
                limit: MAX_VALUE_BYTES,
                ..
            })
        ));
        assert!(matches!(
            storage.set("hello", "other", &too_large),
            Err(StorageError::ValueTooLarge { .. })
        ));

        let values = storage.all("hello").expect("all");
        assert_eq!(values.len(), 1);
        assert_eq!(values.get("token").map(String::as_str), Some("small"));
        assert_eq!(names_in(directory.path()), vec!["hello.json".to_string()]);
    }

    #[test]
    fn rejects_new_entries_beyond_the_entry_limit() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        for index in 0..MAX_ENTRIES {
            storage
                .set("hello", &format!("key-{index}"), "value")
                .expect("set");
        }
        assert_eq!(storage.all("hello").expect("all").len(), MAX_ENTRIES);

        assert!(matches!(
            storage.set("hello", "one-too-many", "value"),
            Err(StorageError::TooManyEntries {
                count: MAX_ENTRIES,
                limit: MAX_ENTRIES
            })
        ));
        assert_eq!(storage.all("hello").expect("all").len(), MAX_ENTRIES);

        // Updating a key that is already there stays possible, and removing
        // one frees a slot again.
        storage.set("hello", "key-0", "changed").expect("update");
        assert_eq!(
            storage.get("hello", "key-0").expect("get"),
            Some("changed".into())
        );
        assert_eq!(
            storage.remove("hello", "key-1").expect("remove"),
            Some("value".into())
        );
        storage.set("hello", "one-too-many", "value").expect("set");
        assert_eq!(storage.all("hello").expect("all").len(), MAX_ENTRIES);
        assert_eq!(names_in(directory.path()), vec!["hello.json".to_string()]);
    }

    #[test]
    fn rejects_writes_beyond_the_total_quota() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        let chunk = "v".repeat(MAX_VALUE_BYTES);
        let fits = MAX_TOTAL_BYTES / MAX_VALUE_BYTES;
        for index in 0..fits {
            storage
                .set("hello", &format!("key-{index}"), &chunk)
                .expect("set");
        }

        let result = storage.set("hello", "key-over-quota", &chunk);
        match result {
            Err(StorageError::QuotaExceeded { size, limit }) => {
                assert_eq!(limit, MAX_TOTAL_BYTES);
                assert!(size > MAX_TOTAL_BYTES);
            }
            other => panic!("expected a quota error, got {other:?}"),
        }

        let values = storage.all("hello").expect("all");
        assert_eq!(
            values.len(),
            fits,
            "the refused write must not add an entry"
        );
        assert_eq!(
            values.get("key-0").map(String::as_str),
            Some(chunk.as_str())
        );
        assert_eq!(names_in(directory.path()), vec!["hello.json".to_string()]);
    }

    #[test]
    fn an_interrupted_write_leaves_the_previous_file_alone() {
        let directory = crate::fixture_dir();
        let root = directory.path();
        let storage = PluginStorage::new(root);
        storage.set("hello", "token", "before").expect("set");
        let target = root.join("hello.json");
        let before = std::fs::read(&target).expect("read");

        // The write stops before the temporary file can be created.
        let missing = root.join("missing-dir").join("hello.json.tmp");
        let error = write_atomic(&missing, &target, b"{\"token\":\"after\"}").unwrap_err();
        assert!(matches!(error, StorageError::Io(_)));
        assert_eq!(std::fs::read(&target).expect("read"), before);
        assert_eq!(
            storage.get("hello", "token").expect("get"),
            Some("before".into())
        );

        // The write stops after the temporary file exists: the target keeps
        // its old content and the temporary file is cleaned up.
        let blocked = root.join("blocked.json");
        std::fs::create_dir_all(blocked.join("inner")).expect("mkdir");
        let temporary = root.join("blocked.json.1.1.tmp");
        let error = write_atomic(&temporary, &blocked, b"{}").unwrap_err();
        assert!(matches!(error, StorageError::Io(_)));
        assert!(!temporary.exists(), "the temporary file must be removed");
        assert!(blocked.join("inner").exists());

        assert_eq!(
            names_in(root),
            vec!["blocked.json".to_string(), "hello.json".to_string()]
        );
    }

    #[test]
    fn a_temporary_file_left_by_a_crash_does_not_change_the_data() {
        let directory = crate::fixture_dir();
        let root = directory.path();
        let storage = PluginStorage::new(root);
        storage.set("hello", "token", "kept").expect("set");
        std::fs::write(
            root.join("hello.json.7.1234.tmp"),
            b"{\"token\":\"from an interrupted write\"}",
        )
        .expect("write stale temporary file");

        assert_eq!(
            storage.get("hello", "token").expect("get"),
            Some("kept".into())
        );
        assert_eq!(storage.all("hello").expect("all").len(), 1);

        // The next write replaces the real file only.
        storage.set("hello", "token", "new").expect("set");
        assert_eq!(
            storage.get("hello", "token").expect("get"),
            Some("new".into())
        );
        assert_eq!(
            names_in(root),
            vec![
                "hello.json".to_string(),
                "hello.json.7.1234.tmp".to_string()
            ]
        );
    }

    #[test]
    fn writes_leave_no_temporary_file_in_the_storage_root() {
        let directory = crate::fixture_dir();
        let storage = PluginStorage::new(directory.path());
        storage.set("hello", "token", "abc").expect("set");
        storage.set("hello", "token", "def").expect("overwrite");
        storage.set("other", "count", "1").expect("set");
        storage.remove("other", "count").expect("remove");
        assert_eq!(
            names_in(directory.path()),
            vec!["hello.json".to_string(), "other.json".to_string()]
        );
    }
}
