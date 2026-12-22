//! Bridges the platform keyring adapter onto the core secret contract.
//!
//! The core crate owns the rules (namespaces, size limits, the promise that
//! a value is never rendered), the platform crate owns the system specific
//! part. This module is the thin seam between the two.
//!
//! The default backend is process memory. The system keychain is only used
//! when the user asked for it explicitly with `FLICKDASH_SECRET_STORE`,
//! and the platform adapter reports `NotSupported` until a platform
//! implementation exists. No secret therefore reaches the disk or the
//! system keychain by accident.

use flickdash_core::secrets::{SecretBackend, SecretError, SecretStore, SecretValue};
use flickdash_platform::keyring::{KeyringError, KeyringStore};

/// A [`SecretStore`] that delegates to a platform keyring adapter.
pub struct KeyringSecretStore {
    inner: Box<dyn KeyringStore>,
}

impl KeyringSecretStore {
    /// Opens the backend the environment asks for.
    pub fn open_configured() -> Self {
        Self {
            inner: flickdash_platform::keyring::open_configured_keyring(),
        }
    }
}

impl Default for KeyringSecretStore {
    fn default() -> Self {
        Self::open_configured()
    }
}

impl SecretStore for KeyringSecretStore {
    fn backend(&self) -> SecretBackend {
        match self.inner.backend() {
            flickdash_platform::keyring::KeyringBackend::Memory => SecretBackend::Memory,
            flickdash_platform::keyring::KeyringBackend::SystemKeychain => {
                SecretBackend::SystemKeychain
            }
        }
    }

    fn put(&self, extension: &str, key: &str, value: &str) -> Result<(), SecretError> {
        self.inner.set(extension, key, value).map_err(map_error)
    }

    fn get(&self, extension: &str, key: &str) -> Result<SecretValue, SecretError> {
        self.inner
            .get(extension, key)
            .map(|value| SecretValue::new(value.expose_owned()))
            .map_err(map_error)
    }

    fn delete(&self, extension: &str, key: &str) -> Result<(), SecretError> {
        self.inner.delete(extension, key).map_err(map_error)
    }

    fn list(&self, extension: &str) -> Result<Vec<String>, SecretError> {
        self.inner.list_keys(extension).map_err(map_error)
    }

    fn list_extensions(&self) -> Result<Vec<String>, SecretError> {
        self.inner.list_namespaces().map_err(map_error)
    }

    fn erase_extension(&self, extension: &str) -> Result<usize, SecretError> {
        self.inner.delete_by_namespace(extension).map_err(map_error)
    }
}

fn map_error(error: KeyringError) -> SecretError {
    match error {
        KeyringError::NotFound => SecretError::NotFound,
        KeyringError::NotSupported => SecretError::NotSupported,
        KeyringError::PermissionDenied => SecretError::PermissionDenied,
        KeyringError::InvalidKey => SecretError::InvalidKey,
        KeyringError::InvalidNamespace => SecretError::InvalidNamespace,
        KeyringError::TooLarge { size, limit } => SecretError::TooLarge { size, limit },
        KeyringError::Backend(message) => SecretError::Backend(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::secrets::SecretError;

    #[test]
    fn the_default_backend_keeps_everything_in_memory() {
        let store = KeyringSecretStore::open_configured();
        assert_eq!(store.backend(), SecretBackend::Memory);
        store.put("ext", "key", "value").unwrap();
        assert_eq!(store.get("ext", "key").unwrap().expose(), "value");
        assert_eq!(store.list("ext").unwrap(), vec!["key".to_string()]);
        assert_eq!(store.erase_extension("ext").unwrap(), 1);
        assert_eq!(store.get("ext", "key").unwrap_err(), SecretError::NotFound);
    }
}
