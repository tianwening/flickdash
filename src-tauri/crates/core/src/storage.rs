use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("invalid extension name: {0}")]
    InvalidExtension(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

pub struct PluginStorage {
    root: PathBuf,
}

fn validate_extension(extension: &str) -> Result<(), StorageError> {
    let valid = !extension.is_empty()
        && extension.len() <= 64
        && extension
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || value == '-' || value == '_' || value == '.');
    if valid && !extension.starts_with('.') {
        Ok(())
    } else {
        Err(StorageError::InvalidExtension(extension.to_string()))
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
        let path = self.path_for(extension)?;
        std::fs::create_dir_all(&self.root)?;
        let bytes = serde_json::to_vec(values)?;
        std::fs::write(path, bytes)?;
        Ok(())
    }

    pub fn get(&self, extension: &str, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self.read(extension)?.get(key).cloned())
    }

    pub fn set(&self, extension: &str, key: &str, value: &str) -> Result<(), StorageError> {
        let mut values = self.read(extension)?;
        values.insert(key.to_string(), value.to_string());
        self.write(extension, &values)
    }

    pub fn remove(&self, extension: &str, key: &str) -> Result<Option<String>, StorageError> {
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

    #[test]
    fn round_trips_values_per_extension() {
        let directory = tempfile::tempdir().expect("tempdir");
        let storage = PluginStorage::new(directory.path());
        assert_eq!(storage.get("hello", "token").expect("get"), None);
        storage.set("hello", "token", "abc").expect("set");
        storage.set("hello", "count", "1").expect("set");
        storage.set("other", "token", "xyz").expect("set");
        assert_eq!(storage.get("hello", "token").expect("get"), Some("abc".into()));
        assert_eq!(storage.get("other", "token").expect("get"), Some("xyz".into()));
        assert_eq!(storage.all("hello").expect("all").len(), 2);
        assert_eq!(storage.remove("hello", "token").expect("remove"), Some("abc".into()));
        assert_eq!(storage.get("hello", "token").expect("get"), None);
    }

    #[test]
    fn rejects_traversal_in_extension_names() {
        let directory = tempfile::tempdir().expect("tempdir");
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
}
