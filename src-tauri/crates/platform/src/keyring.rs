//! Cross-platform OS keyring adapter boundary.
//!
//! In tests and unattended environments (`FLICKDASH_SECRET_STORE=memory` or
//! by default), operations run against [`MemoryKeyringStore`] and never touch
//! the real OS keychain. Real OS backends stay behind strict `cfg` boundaries
//! and report [`KeyringError::NotSupported`] until explicitly enabled.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::RwLock;

pub const SECRET_STORE_ENV: &str = "FLICKDASH_SECRET_STORE";
pub const MAX_NAMESPACE_BYTES: usize = 64;
pub const MAX_KEY_BYTES: usize = 256;
pub const MAX_VALUE_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyringBackend {
    Memory,
    SystemKeychain,
}

#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum KeyringError {
    #[error("secret not found")]
    NotFound,
    #[error("system keychain is not available")]
    NotSupported,
    #[error("system keychain denied access")]
    PermissionDenied,
    #[error("keychain backend error: {0}")]
    Backend(String),
    #[error("invalid key")]
    InvalidKey,
    #[error("invalid namespace")]
    InvalidNamespace,
    #[error("secret value exceeds {limit} bytes (got {size})")]
    TooLarge { size: usize, limit: usize },
}

#[derive(Clone, PartialEq, Eq)]
pub struct KeyringValue(String);

impl KeyringValue {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn expose_owned(&self) -> String {
        self.0.clone()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for KeyringValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("KeyringValue(<redacted>)")
    }
}

impl fmt::Display for KeyringValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

pub trait KeyringStore: Send + Sync {
    fn backend(&self) -> KeyringBackend;
    fn set(&self, namespace: &str, key: &str, value: &str) -> Result<(), KeyringError>;
    fn get(&self, namespace: &str, key: &str) -> Result<KeyringValue, KeyringError>;
    fn delete(&self, namespace: &str, key: &str) -> Result<(), KeyringError>;
    fn list_keys(&self, namespace: &str) -> Result<Vec<String>, KeyringError>;
    fn list_namespaces(&self) -> Result<Vec<String>, KeyringError>;
    fn delete_by_namespace(&self, namespace: &str) -> Result<usize, KeyringError>;
}

fn is_valid_namespace(namespace: &str) -> bool {
    !namespace.is_empty()
        && namespace.len() <= MAX_NAMESPACE_BYTES
        && !namespace.starts_with('.')
        && namespace.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || character == '-'
                || character == '_'
                || character == '.'
        })
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY_BYTES
        && !key.starts_with('.')
        && key.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || character == '-'
                || character == '_'
                || character == '.'
                || character == ':'
        })
}

#[derive(Debug, Default)]
pub struct MemoryKeyringStore {
    entries: RwLock<BTreeMap<String, BTreeMap<String, KeyringValue>>>,
}

impl MemoryKeyringStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(
        &self,
    ) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, BTreeMap<String, KeyringValue>>> {
        self.entries
            .read()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn write(
        &self,
    ) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, BTreeMap<String, KeyringValue>>> {
        self.entries
            .write()
            .unwrap_or_else(|error| error.into_inner())
    }
}

impl KeyringStore for MemoryKeyringStore {
    fn backend(&self) -> KeyringBackend {
        KeyringBackend::Memory
    }

    fn set(&self, namespace: &str, key: &str, value: &str) -> Result<(), KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        if value.len() > MAX_VALUE_BYTES {
            return Err(KeyringError::TooLarge {
                size: value.len(),
                limit: MAX_VALUE_BYTES,
            });
        }
        self.write()
            .entry(namespace.to_owned())
            .or_default()
            .insert(key.to_owned(), KeyringValue::new(value.to_owned()));
        Ok(())
    }

    fn get(&self, namespace: &str, key: &str) -> Result<KeyringValue, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        self.read()
            .get(namespace)
            .and_then(|bucket| bucket.get(key))
            .cloned()
            .ok_or(KeyringError::NotFound)
    }

    fn delete(&self, namespace: &str, key: &str) -> Result<(), KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        let mut entries = self.write();
        if let Some(bucket) = entries.get_mut(namespace) {
            bucket.remove(key);
            if bucket.is_empty() {
                entries.remove(namespace);
            }
        }
        Ok(())
    }

    fn list_keys(&self, namespace: &str) -> Result<Vec<String>, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        let entries = self.read();
        let bucket = entries.get(namespace).ok_or(KeyringError::NotFound)?;
        Ok(bucket.keys().cloned().collect())
    }

    fn list_namespaces(&self) -> Result<Vec<String>, KeyringError> {
        Ok(self.read().keys().cloned().collect())
    }

    fn delete_by_namespace(&self, namespace: &str) -> Result<usize, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        Ok(self
            .write()
            .remove(namespace)
            .map(|bucket| bucket.len())
            .unwrap_or(0))
    }
}

#[cfg(target_os = "macos")]
mod os_backend {
    use security_framework::passwords::{
        delete_generic_password, get_generic_password, set_generic_password,
    };

    use super::{configured_backend, KeyringBackend, KeyringError, KeyringValue};

    const SERVICE_PREFIX: &str = "flickdash.";
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
    const ERR_SEC_AUTH_FAILED: i32 = -25293;
    const ERR_SEC_INTERACTION_NOT_ALLOWED: i32 = -25308;

    fn ensure_enabled() -> Result<(), KeyringError> {
        if configured_backend() == KeyringBackend::SystemKeychain {
            Ok(())
        } else {
            Err(KeyringError::NotSupported)
        }
    }

    fn service_name(namespace: &str) -> String {
        format!("{SERVICE_PREFIX}{namespace}")
    }

    fn map_error(error: security_framework::base::Error) -> KeyringError {
        match error.code() {
            ERR_SEC_ITEM_NOT_FOUND => KeyringError::NotFound,
            ERR_SEC_AUTH_FAILED | ERR_SEC_INTERACTION_NOT_ALLOWED => KeyringError::PermissionDenied,
            code => KeyringError::Backend(format!("OSStatus {code}")),
        }
    }

    pub fn set(namespace: &str, key: &str, value: &str) -> Result<(), KeyringError> {
        ensure_enabled()?;
        let service = service_name(namespace);
        set_generic_password(&service, key, value.as_bytes()).map_err(map_error)
    }

    pub fn get(namespace: &str, key: &str) -> Result<KeyringValue, KeyringError> {
        ensure_enabled()?;
        let service = service_name(namespace);
        let bytes = get_generic_password(&service, key).map_err(map_error)?;
        let text = String::from_utf8(bytes)
            .map_err(|_| KeyringError::Backend("stored secret is not valid UTF-8".to_owned()))?;
        Ok(KeyringValue::new(text))
    }

    pub fn delete(namespace: &str, key: &str) -> Result<(), KeyringError> {
        ensure_enabled()?;
        let service = service_name(namespace);
        match delete_generic_password(&service, key) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(error) => Err(map_error(error)),
        }
    }

    pub fn list_keys(_namespace: &str) -> Result<Vec<String>, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }

    pub fn list_namespaces() -> Result<Vec<String>, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }

    pub fn delete_by_namespace(_namespace: &str) -> Result<usize, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }
}

#[cfg(target_os = "windows")]
mod os_backend {
    use super::{configured_backend, KeyringBackend, KeyringError, KeyringValue};

    const SERVICE_PREFIX: &str = "flickdash.";

    fn ensure_enabled() -> Result<(), KeyringError> {
        if configured_backend() == KeyringBackend::SystemKeychain {
            Ok(())
        } else {
            Err(KeyringError::NotSupported)
        }
    }

    fn target_name(namespace: &str, key: &str) -> String {
        format!("{SERVICE_PREFIX}{namespace}/{key}")
    }

    pub fn set(_namespace: &str, _key: &str, _value: &str) -> Result<(), KeyringError> {
        ensure_enabled()?;
        let _target = target_name(_namespace, _key);
        Err(KeyringError::NotSupported)
    }

    pub fn get(_namespace: &str, _key: &str) -> Result<KeyringValue, KeyringError> {
        ensure_enabled()?;
        let _target = target_name(_namespace, _key);
        Err(KeyringError::NotSupported)
    }

    pub fn delete(_namespace: &str, _key: &str) -> Result<(), KeyringError> {
        ensure_enabled()?;
        let _target = target_name(_namespace, _key);
        Err(KeyringError::NotSupported)
    }

    pub fn list_keys(_namespace: &str) -> Result<Vec<String>, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }

    pub fn list_namespaces() -> Result<Vec<String>, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }

    pub fn delete_by_namespace(_namespace: &str) -> Result<usize, KeyringError> {
        ensure_enabled()?;
        Err(KeyringError::NotSupported)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod os_backend {
    use super::{KeyringError, KeyringValue};

    pub fn set(_namespace: &str, _key: &str, _value: &str) -> Result<(), KeyringError> {
        Err(KeyringError::NotSupported)
    }

    pub fn get(_namespace: &str, _key: &str) -> Result<KeyringValue, KeyringError> {
        Err(KeyringError::NotSupported)
    }

    pub fn delete(_namespace: &str, _key: &str) -> Result<(), KeyringError> {
        Err(KeyringError::NotSupported)
    }

    pub fn list_keys(_namespace: &str) -> Result<Vec<String>, KeyringError> {
        Err(KeyringError::NotSupported)
    }

    pub fn list_namespaces() -> Result<Vec<String>, KeyringError> {
        Err(KeyringError::NotSupported)
    }

    pub fn delete_by_namespace(_namespace: &str) -> Result<usize, KeyringError> {
        Err(KeyringError::NotSupported)
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeyringStore;

impl OsKeyringStore {
    pub fn new() -> Self {
        Self
    }
}

impl KeyringStore for OsKeyringStore {
    fn backend(&self) -> KeyringBackend {
        KeyringBackend::SystemKeychain
    }

    fn set(&self, namespace: &str, key: &str, value: &str) -> Result<(), KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        if value.len() > MAX_VALUE_BYTES {
            return Err(KeyringError::TooLarge {
                size: value.len(),
                limit: MAX_VALUE_BYTES,
            });
        }
        os_backend::set(namespace, key, value)
    }

    fn get(&self, namespace: &str, key: &str) -> Result<KeyringValue, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        os_backend::get(namespace, key)
    }

    fn delete(&self, namespace: &str, key: &str) -> Result<(), KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        if !is_valid_key(key) {
            return Err(KeyringError::InvalidKey);
        }
        os_backend::delete(namespace, key)
    }

    fn list_keys(&self, namespace: &str) -> Result<Vec<String>, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        os_backend::list_keys(namespace)
    }

    fn list_namespaces(&self) -> Result<Vec<String>, KeyringError> {
        os_backend::list_namespaces()
    }

    fn delete_by_namespace(&self, namespace: &str) -> Result<usize, KeyringError> {
        if !is_valid_namespace(namespace) {
            return Err(KeyringError::InvalidNamespace);
        }
        os_backend::delete_by_namespace(namespace)
    }
}

/// Selects the keyring backend from `FLICKDASH_SECRET_STORE`.
///
/// Defaults to [`KeyringBackend::Memory`] so tests and unattended runs never
/// touch the real OS keychain.
pub fn configured_backend() -> KeyringBackend {
    match std::env::var(SECRET_STORE_ENV).as_deref() {
        Ok("system") | Ok("keychain") => KeyringBackend::SystemKeychain,
        _ => KeyringBackend::Memory,
    }
}

pub fn open_configured_keyring() -> Box<dyn KeyringStore> {
    match configured_backend() {
        KeyringBackend::Memory => Box::new(MemoryKeyringStore::new()),
        KeyringBackend::SystemKeychain => Box::new(OsKeyringStore::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_keyring_supports_crud_and_namespace_isolation() {
        let store = MemoryKeyringStore::new();
        assert_eq!(store.backend(), KeyringBackend::Memory);

        store.set("ext-a", "token", "alpha-val").unwrap();
        store.set("ext-a", "api_key", "alpha-key").unwrap();
        store.set("ext-b", "token", "beta-val").unwrap();

        assert_eq!(store.get("ext-a", "token").unwrap().expose(), "alpha-val");
        assert_eq!(store.get("ext-b", "token").unwrap().expose(), "beta-val");
        assert_eq!(
            store.list_keys("ext-a").unwrap(),
            vec!["api_key".to_owned(), "token".to_owned()]
        );
        assert_eq!(
            store.list_namespaces().unwrap(),
            vec!["ext-a".to_owned(), "ext-b".to_owned()]
        );

        store.delete("ext-a", "api_key").unwrap();
        assert_eq!(
            store.get("ext-a", "api_key").unwrap_err(),
            KeyringError::NotFound
        );
        assert_eq!(store.delete_by_namespace("ext-a").unwrap(), 1);
        assert_eq!(
            store.list_keys("ext-a").unwrap_err(),
            KeyringError::NotFound
        );
        assert_eq!(store.get("ext-b", "token").unwrap().expose(), "beta-val");
    }

    #[test]
    fn os_keyring_reports_not_supported_without_touching_keychain() {
        let store = OsKeyringStore::new();
        assert_eq!(store.backend(), KeyringBackend::SystemKeychain);
        assert_eq!(
            store.set("ext-a", "token", "val").unwrap_err(),
            KeyringError::NotSupported
        );
        assert_eq!(
            store.get("ext-a", "token").unwrap_err(),
            KeyringError::NotSupported
        );
        assert_eq!(
            store.delete("ext-a", "token").unwrap_err(),
            KeyringError::NotSupported
        );
        assert_eq!(
            store.list_keys("ext-a").unwrap_err(),
            KeyringError::NotSupported
        );
        assert_eq!(
            store.list_namespaces().unwrap_err(),
            KeyringError::NotSupported
        );
        assert_eq!(
            store.delete_by_namespace("ext-a").unwrap_err(),
            KeyringError::NotSupported
        );
    }

    #[test]
    fn keyring_value_redacts_in_debug_and_display() {
        let value = KeyringValue::new("super-secret".to_owned());
        assert_eq!(format!("{value:?}"), "KeyringValue(<redacted>)");
        assert_eq!(format!("{value}"), "<redacted>");
        assert_eq!(value.expose(), "super-secret");
        assert_eq!(value.len(), 12);
        assert!(!value.is_empty());
    }

    #[test]
    fn keyring_validates_namespace_key_and_size() {
        let store = MemoryKeyringStore::new();
        assert_eq!(
            store.set("", "k", "v").unwrap_err(),
            KeyringError::InvalidNamespace
        );
        assert_eq!(
            store.set("ext", "bad key", "v").unwrap_err(),
            KeyringError::InvalidKey
        );
        let oversized = "x".repeat(MAX_VALUE_BYTES + 1);
        assert_eq!(
            store.set("ext", "k", &oversized).unwrap_err(),
            KeyringError::TooLarge {
                size: oversized.len(),
                limit: MAX_VALUE_BYTES,
            }
        );
    }
}
