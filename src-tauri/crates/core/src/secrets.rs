//! Cross-platform secret storage abstraction.
//!
//! Credentials never belong in SQLite. The launcher database holds
//! preferences, usage records and the application index cache, but nothing in
//! it should ever hold a token or an API key. This module keeps that rule in
//! one place:
//!
//! * [`SecretStore`] is the trait every platform backend implements.
//! * [`InMemorySecretStore`] is the reference implementation. It holds
//!   everything in process memory, is used by the tests and is the fallback
//!   when no system keychain is available.
//! * [`SystemKeychainStore`] is the shape of a real OS keychain backend. It
//!   reports [`SecretError::NotSupported`] until a platform adapter is
//!   written, so no secret is ever silently written somewhere unsafe.
//!
//! Two invariants hold for every implementation:
//!
//! 1. Secrets are namespaced per extension. Two extensions may use the same
//!    key without seeing each other's value.
//! 2. A secret value is never rendered. [`SecretValue`] redacts itself in
//!    `Debug` and `Display`, and every error in this module describes the
//!    failure without quoting the value.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::RwLock;

/// The longest accepted extension identifier, in bytes.
pub const MAX_EXTENSION_BYTES: usize = 64;
/// The longest accepted secret key, in bytes.
pub const MAX_KEY_BYTES: usize = 256;
/// The largest accepted secret value, in bytes.
pub const MAX_SECRET_BYTES: usize = 16 * 1024;

/// Every way a secret operation can fail.
///
/// The variants are graded so the host can tell "the caller asked for
/// something impossible" from "the backend is unhappy" from "this machine has
/// no keychain at all".
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// No secret is stored under that namespace and key.
    #[error("error.secret.not_found")]
    NotFound,
    /// This machine has no usable system keychain.
    #[error("error.secret.no_backend")]
    NotSupported,
    /// The keychain exists but refused the operation.
    #[error("error.secret.access_denied")]
    PermissionDenied,
    /// The backend failed for a reason it could not grade.
    #[error("error.secret.backend_failed: {0}")]
    Backend(String),
    /// The key is empty, too long or holds characters the host rejects.
    #[error("error.secret.invalid_name")]
    InvalidKey,
    /// The extension identifier is empty, too long or malformed.
    #[error("error.secret.invalid_namespace")]
    InvalidNamespace,
    /// The value is larger than the host accepts.
    #[error("error.secret.value_too_large: size={size}, limit={limit}")]
    TooLarge { size: usize, limit: usize },
}

impl SecretError {
    /// Whether retrying the same call could plausibly succeed.
    ///
    /// A rejected key or namespace will be rejected again, so those are not
    /// worth retrying. A busy or unhappy backend is.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            SecretError::PermissionDenied | SecretError::Backend(_) | SecretError::NotSupported
        )
    }

    /// Whether the caller can fix the call by changing the request.
    pub fn is_user_error(&self) -> bool {
        matches!(
            self,
            SecretError::InvalidKey | SecretError::InvalidNamespace | SecretError::TooLarge { .. }
        )
    }
}

/// A secret value that refuses to render itself.
///
/// The value is reachable through [`SecretValue::expose`], which makes every
/// read an explicit, greppable decision. `Debug` and `Display` print a
/// placeholder, so a secret cannot leak through a log line, a panic message
/// or a `#[derive(Debug)]` struct.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(String);

impl SecretValue {
    /// Wraps a plain value.
    pub fn new(value: String) -> Self {
        SecretValue(value)
    }

    /// Returns the plain value.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Copies the plain value out.
    pub fn expose_owned(&self) -> String {
        self.0.clone()
    }

    /// The length of the value, in bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether the value is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretValue(<redacted>)")
    }
}

impl fmt::Display for SecretValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("<redacted>")
    }
}

/// A validated extension identifier.
///
/// The namespace is what keeps two plugins apart: the same key in two
/// namespaces are two different secrets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretNamespace(String);

impl SecretNamespace {
    /// Validates an extension identifier and wraps it.
    pub fn new(extension: &str) -> Result<Self, SecretError> {
        if !is_valid_extension(extension) {
            return Err(SecretError::InvalidNamespace);
        }
        Ok(SecretNamespace(extension.to_owned()))
    }

    /// The validated identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SecretNamespace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn is_valid_extension(extension: &str) -> bool {
    !extension.is_empty()
        && extension.len() <= MAX_EXTENSION_BYTES
        && !extension.starts_with('.')
        && extension.chars().all(|value| {
            value.is_ascii_alphanumeric() || value == '-' || value == '_' || value == '.'
        })
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY_BYTES
        && !key.starts_with('.')
        && key.chars().all(|value| {
            value.is_ascii_alphanumeric()
                || value == '-'
                || value == '_'
                || value == '.'
                || value == ':'
        })
}

/// The storage backend a [`SecretStore`] speaks to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretBackend {
    /// Process memory only. Values disappear when the process exits.
    Memory,
    /// The operating system keychain.
    SystemKeychain,
}

/// A place where secrets live.
///
/// Implementations must not write secrets into the launcher database, must
/// keep namespaces apart and must wipe a namespace completely when the
/// extension is uninstalled.
pub trait SecretStore: Send + Sync {
    /// Which backend this store talks to.
    fn backend(&self) -> SecretBackend;

    /// Stores a value, replacing any previous value under that key.
    fn put(&self, extension: &str, key: &str, value: &str) -> Result<(), SecretError>;

    /// Reads a value.
    fn get(&self, extension: &str, key: &str) -> Result<SecretValue, SecretError>;

    /// Removes a value. Removing a missing key is not an error.
    fn delete(&self, extension: &str, key: &str) -> Result<(), SecretError>;

    /// Lists the keys of one namespace, sorted.
    fn list(&self, extension: &str) -> Result<Vec<String>, SecretError>;

    /// Lists the namespaces that hold at least one secret.
    fn list_extensions(&self) -> Result<Vec<String>, SecretError>;

    /// Wipes every secret of one namespace and reports how many were removed.
    ///
    /// This is what an uninstall calls, so no secret of a removed extension
    /// can survive in the keychain.
    fn erase_extension(&self, extension: &str) -> Result<usize, SecretError>;
}

/// The reference [`SecretStore`], holding every secret in process memory.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    namespaces: RwLock<BTreeMap<String, BTreeMap<String, SecretValue>>>,
}

impl InMemorySecretStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        InMemorySecretStore {
            namespaces: RwLock::new(BTreeMap::new()),
        }
    }

    fn read(
        &self,
    ) -> std::sync::RwLockReadGuard<'_, BTreeMap<String, BTreeMap<String, SecretValue>>> {
        self.namespaces
            .read()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn write(
        &self,
    ) -> std::sync::RwLockWriteGuard<'_, BTreeMap<String, BTreeMap<String, SecretValue>>> {
        self.namespaces
            .write()
            .unwrap_or_else(|error| error.into_inner())
    }
}

impl SecretStore for InMemorySecretStore {
    fn backend(&self) -> SecretBackend {
        SecretBackend::Memory
    }

    fn put(&self, extension: &str, key: &str, value: &str) -> Result<(), SecretError> {
        let namespace = SecretNamespace::new(extension)?;
        if !is_valid_key(key) {
            return Err(SecretError::InvalidKey);
        }
        if value.len() > MAX_SECRET_BYTES {
            return Err(SecretError::TooLarge {
                size: value.len(),
                limit: MAX_SECRET_BYTES,
            });
        }
        let mut namespaces = self.write();
        namespaces
            .entry(namespace.as_str().to_owned())
            .or_default()
            .insert(key.to_owned(), SecretValue::new(value.to_owned()));
        Ok(())
    }

    fn get(&self, extension: &str, key: &str) -> Result<SecretValue, SecretError> {
        let namespace = SecretNamespace::new(extension)?;
        if !is_valid_key(key) {
            return Err(SecretError::InvalidKey);
        }
        let namespaces = self.read();
        namespaces
            .get(namespace.as_str())
            .and_then(|entries| entries.get(key))
            .cloned()
            .ok_or(SecretError::NotFound)
    }

    fn delete(&self, extension: &str, key: &str) -> Result<(), SecretError> {
        let namespace = SecretNamespace::new(extension)?;
        if !is_valid_key(key) {
            return Err(SecretError::InvalidKey);
        }
        let mut namespaces = self.write();
        if let Some(entries) = namespaces.get_mut(namespace.as_str()) {
            entries.remove(key);
            if entries.is_empty() {
                namespaces.remove(namespace.as_str());
            }
        }
        Ok(())
    }

    fn list(&self, extension: &str) -> Result<Vec<String>, SecretError> {
        let namespace = SecretNamespace::new(extension)?;
        let namespaces = self.read();
        let entries = namespaces
            .get(namespace.as_str())
            .ok_or(SecretError::NotFound)?;
        Ok(entries.keys().cloned().collect())
    }

    fn list_extensions(&self) -> Result<Vec<String>, SecretError> {
        Ok(self.read().keys().cloned().collect())
    }

    fn erase_extension(&self, extension: &str) -> Result<usize, SecretError> {
        let namespace = SecretNamespace::new(extension)?;
        let mut namespaces = self.write();
        match namespaces.remove(namespace.as_str()) {
            Some(entries) => Ok(entries.len()),
            None => Ok(0),
        }
    }
}

/// The shape of a real operating system keychain backend.
///
/// The host has no keychain adapter yet, so every call reports
/// [`SecretError::NotSupported`] instead of quietly falling back to a file on
/// disk. The platform layer will implement this trait; the core keeps the
/// contract.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemKeychainStore;

impl SystemKeychainStore {
    /// Creates the adapter.
    pub fn new() -> Self {
        SystemKeychainStore
    }
}

impl SecretStore for SystemKeychainStore {
    fn backend(&self) -> SecretBackend {
        SecretBackend::SystemKeychain
    }

    fn put(&self, extension: &str, key: &str, value: &str) -> Result<(), SecretError> {
        let _ = (extension, key, value);
        Err(SecretError::NotSupported)
    }

    fn get(&self, extension: &str, key: &str) -> Result<SecretValue, SecretError> {
        let _ = (extension, key);
        Err(SecretError::NotSupported)
    }

    fn delete(&self, extension: &str, key: &str) -> Result<(), SecretError> {
        let _ = (extension, key);
        Err(SecretError::NotSupported)
    }

    fn list(&self, extension: &str) -> Result<Vec<String>, SecretError> {
        let _ = extension;
        Err(SecretError::NotSupported)
    }

    fn list_extensions(&self) -> Result<Vec<String>, SecretError> {
        Err(SecretError::NotSupported)
    }

    fn erase_extension(&self, extension: &str) -> Result<usize, SecretError> {
        let _ = extension;
        Err(SecretError::NotSupported)
    }
}

/// Wipes a namespace and reports how many secrets were removed.
///
/// Uninstalling an extension calls this, so a removed plugin leaves nothing
/// behind in the keychain.
pub fn erase_extension(store: &dyn SecretStore, extension: &str) -> Result<usize, SecretError> {
    store.erase_extension(extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> InMemorySecretStore {
        InMemorySecretStore::new()
    }

    #[test]
    fn stores_and_reads_a_secret() {
        let store = store();
        store.put("demo", "token", "s3cr3t").unwrap();
        let value = store.get("demo", "token").unwrap();
        assert_eq!(value.expose(), "s3cr3t");
    }

    #[test]
    fn missing_secret_reports_not_found() {
        let store = store();
        assert_eq!(
            store.get("demo", "absent").unwrap_err(),
            SecretError::NotFound
        );
    }

    #[test]
    fn namespaces_do_not_collide() {
        let store = store();
        store.put("alpha", "token", "first").unwrap();
        store.put("beta", "token", "second").unwrap();
        assert_eq!(store.get("alpha", "token").unwrap().expose(), "first");
        assert_eq!(store.get("beta", "token").unwrap().expose(), "second");
    }

    #[test]
    fn erase_extension_removes_only_that_namespace() {
        let store = store();
        store.put("alpha", "a", "1").unwrap();
        store.put("alpha", "b", "2").unwrap();
        store.put("beta", "a", "3").unwrap();
        let removed = erase_extension(&store, "alpha").unwrap();
        assert_eq!(removed, 2);
        assert_eq!(store.list("alpha").unwrap_err(), SecretError::NotFound);
        assert_eq!(store.get("beta", "a").unwrap().expose(), "3");
    }

    #[test]
    fn erase_extension_of_unknown_namespace_is_zero() {
        let store = store();
        assert_eq!(erase_extension(&store, "ghost").unwrap(), 0);
    }

    #[test]
    fn rejects_invalid_namespaces() {
        let store = store();
        for extension in ["", ".hidden", "has space", "sla/sh", &"x".repeat(65)] {
            assert_eq!(
                store.put(extension, "token", "x").unwrap_err(),
                SecretError::InvalidNamespace
            );
        }
    }

    #[test]
    fn rejects_invalid_keys() {
        let store = store();
        for key in ["", ".hidden", "has space", "sla/sh", &"x".repeat(257)] {
            assert_eq!(
                store.put("demo", key, "x").unwrap_err(),
                SecretError::InvalidKey
            );
        }
        assert_eq!(store.get("demo", "").unwrap_err(), SecretError::InvalidKey);
    }

    #[test]
    fn rejects_oversized_values() {
        let store = store();
        let huge = "x".repeat(MAX_SECRET_BYTES + 1);
        assert_eq!(
            store.put("demo", "token", &huge).unwrap_err(),
            SecretError::TooLarge {
                size: huge.len(),
                limit: MAX_SECRET_BYTES,
            }
        );
        assert_eq!(
            store.get("demo", "token").unwrap_err(),
            SecretError::NotFound
        );
    }

    #[test]
    fn secret_value_never_renders_its_content() {
        let value = SecretValue::new("hunter2".to_owned());
        assert_eq!(format!("{value:?}"), "SecretValue(<redacted>)");
        assert_eq!(format!("{value}"), "<redacted>");
        assert!(!format!("{value:?}{value}").contains("hunter2"));
        assert_eq!(value.expose(), "hunter2");
        assert_eq!(value.len(), 7);
        assert!(!value.is_empty());
    }

    #[test]
    fn errors_never_quote_the_secret() {
        let error = SecretError::Backend("keychain said no".to_owned());
        assert!(!format!("{error:?}{error}").contains("hunter2"));
        assert!(!error.is_user_error());
        assert!(error.is_retryable());
        assert!(SecretError::InvalidKey.is_user_error());
        assert!(!SecretError::InvalidKey.is_retryable());
        assert!(!SecretError::NotFound.is_user_error());
    }

    #[test]
    fn listing_reports_keys_and_extensions() {
        let store = store();
        store.put("alpha", "one", "1").unwrap();
        store.put("alpha", "two", "2").unwrap();
        store.put("beta", "one", "3").unwrap();
        assert_eq!(
            store.list("alpha").unwrap(),
            vec!["one".to_owned(), "two".to_owned()]
        );
        assert_eq!(
            store.list_extensions().unwrap(),
            vec!["alpha".to_owned(), "beta".to_owned()]
        );
    }

    #[test]
    fn delete_removes_one_key_and_forgets_empty_namespace() {
        let store = store();
        store.put("alpha", "one", "1").unwrap();
        store.delete("alpha", "one").unwrap();
        assert_eq!(
            store.get("alpha", "one").unwrap_err(),
            SecretError::NotFound
        );
        assert!(store.list_extensions().unwrap().is_empty());
        store.delete("alpha", "one").unwrap();
    }

    #[test]
    fn system_keychain_reports_not_supported() {
        let store = SystemKeychainStore::new();
        assert_eq!(store.backend(), SecretBackend::SystemKeychain);
        assert_eq!(
            store.put("demo", "k", "v").unwrap_err(),
            SecretError::NotSupported
        );
        assert_eq!(
            store.get("demo", "k").unwrap_err(),
            SecretError::NotSupported
        );
        assert_eq!(
            store.delete("demo", "k").unwrap_err(),
            SecretError::NotSupported
        );
        assert_eq!(store.list("demo").unwrap_err(), SecretError::NotSupported);
        assert_eq!(
            store.list_extensions().unwrap_err(),
            SecretError::NotSupported
        );
        assert_eq!(
            store.erase_extension("demo").unwrap_err(),
            SecretError::NotSupported
        );
    }

    #[test]
    fn namespace_round_trips_its_identifier() {
        let namespace = SecretNamespace::new("demo.plugin").unwrap();
        assert_eq!(namespace.as_str(), "demo.plugin");
        assert_eq!(format!("{namespace}"), "demo.plugin");
        assert!(SecretNamespace::new("bad id").is_err());
    }
}
