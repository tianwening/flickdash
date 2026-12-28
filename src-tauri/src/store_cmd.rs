use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flickdash_core::registry::Registry;
use flickdash_core::store_registry::{
    filter_extensions, install_status, parse_and_validate_registry, validate_archive_url,
    verify_archive_bytes, verify_registry_signature, signature_required, SignatureStatus,
    StoreExtensionView, StoreError, DEFAULT_ALLOWED_HOSTS, DEFAULT_REGISTRY_URL,
    LEGACY_REGISTRY_URL, MAX_ARCHIVE_BYTES, MAX_REGISTRY_BYTES,
};
use flickdash_core::manifest::ExtensionManifest;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreConfig {
    pub default_registry_url: &'static str,
    pub allowed_hosts: &'static [&'static str],
}

#[tauri::command]
pub fn store_get_config() -> StoreConfig {
    StoreConfig {
        default_registry_url: DEFAULT_REGISTRY_URL,
        allowed_hosts: DEFAULT_ALLOWED_HOSTS,
    }
}

#[tauri::command]
pub async fn store_search_extensions(
    registry_json: String,
    query: Option<String>,
    category: Option<String>,
    platform: Option<String>,
    app: AppHandle,
) -> Result<Vec<StoreExtensionView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        search_extensions(
            &app,
            &registry_json,
            query.as_deref(),
            category.as_deref(),
            platform.as_deref(),
        )
    })
    .await
    .map_err(|_| "error.store.fetch_failed".to_string())?
}

fn search_extensions(
    app: &AppHandle,
    registry_json: &str,
    query: Option<&str>,
    category: Option<&str>,
    platform: Option<&str>,
) -> Result<Vec<StoreExtensionView>, String> {
    let state = app.state::<AppState>();
    verify_registry(registry_json)?;
    let registry = parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
        .map_err(|err| err.to_string())?;
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let installed = store.plugins().unwrap_or_default();
    let matches = filter_extensions(
        &registry,
        query.unwrap_or(""),
        category,
        platform,
    );
    Ok(matches
        .into_iter()
        .map(|ext| {
            let (status, installed_version) = install_status(ext, &installed);
            let (installed_permissions, installed_network) = if installed_version.is_some() {
                installed_permission_metadata(&state.data_dir, &ext.id)
            } else {
                (None, None)
            };
            StoreExtensionView {
                extension: ext.clone(),
                status,
                installed_version,
                installed_permissions,
                installed_network,
            }
        })
        .collect())
}

fn installed_permission_metadata(
    data_dir: &Path,
    id: &str,
) -> (Option<Vec<String>>, Option<Vec<String>>) {
    let path = data_dir.join("plugins").join(id).join("package.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return (None, None);
    };
    let Ok(manifest) = ExtensionManifest::parse(&raw) else {
        return (None, None);
    };
    (manifest.permissions, Some(manifest.network))
}

/// Ed25519 public key of the production store index (`flickdash-extensions`).
///
/// Public keys are not secret. The matching private seed (key id
/// `flickdash-store-2026`) lives only in the maintainer's macOS Keychain and
/// CI secret storage; it never enters either repository.
const PRODUCTION_REGISTRY_PUBLIC_KEY: &str = "YxO5rvLQ+7wST3zDWTwqyEYAZ/lzZXgYrezH1aWKt/k=";

/// Optional compile-time override of the trusted store public key.
const BUILD_TIME_REGISTRY_PUBLIC_KEY: Option<&str> = option_env!("FLICKDASH_REGISTRY_PUBLIC_KEY");

fn registry_public_key() -> Option<Vec<u8>> {
    use base64::Engine as _;
    let raw = std::env::var("FLICKDASH_REGISTRY_PUBLIC_KEY")
        .ok()
        .or_else(|| BUILD_TIME_REGISTRY_PUBLIC_KEY.map(str::to_string))
        .unwrap_or_else(|| PRODUCTION_REGISTRY_PUBLIC_KEY.to_string());
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .ok()?;
    (decoded.len() == 32).then_some(decoded)
}

fn verify_registry_with(
    raw: &str,
    public_key: Option<&[u8]>,
    signature_required: bool,
) -> Result<(), String> {
    match verify_registry_signature(raw.as_bytes(), public_key) {
        Ok(SignatureStatus::Verified(_)) => Ok(()),
        Ok(SignatureStatus::Unsigned) => {
            if signature_required {
                Err("error.store.signature_required".into())
            } else {
                Ok(())
            }
        }
        Err(StoreError::SignatureKeyUnavailable) => {
            Err("error.store.signature_unverified".into())
        }
        Err(_) => Err("error.store.signature_invalid".into()),
    }
}

fn verify_registry(raw: &str) -> Result<(), String> {
    let public_key = registry_public_key();
    let required = signature_required(
        std::env::var("FLICKDASH_REQUIRE_REGISTRY_SIGNATURE")
            .ok()
            .as_deref(),
        std::env::var("FLICKDASH_ALLOW_UNSIGNED_REGISTRY")
            .ok()
            .as_deref(),
        public_key.is_some(),
        !cfg!(debug_assertions),
    );
    verify_registry_with(raw, public_key.as_deref(), required)
}

#[tauri::command]
pub async fn store_verify_and_install_local(
    app: AppHandle,
    local_dir: String,
    archive_bytes: Vec<u8>,
    expected_sha256: String,
    expected_size_bytes: usize,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        verify_archive_bytes(&archive_bytes, &expected_sha256, expected_size_bytes)
            .map_err(|err| err.to_string())?;
        let state = app.state::<AppState>();
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        let registry = Registry {
            store: &store,
            data: &state.data_dir,
        };
        let plugin = registry
            .install_or_update(Path::new(&local_dir))
            .map_err(|err| err.to_string())?;
        Ok(plugin.id)
    })
    .await
    .map_err(|_| "error.store.install_failed".to_string())?
}

fn archive_suffix(url: &str) -> &'static str {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        ".tar.gz"
    } else if path.ends_with(".tar") {
        ".tar"
    } else {
        ".zip"
    }
}

fn download_archive(url: &str) -> Result<Vec<u8>, String> {
    validate_archive_url(url, DEFAULT_ALLOWED_HOSTS).map_err(|err| err.to_string())?;
    let response = ureq::get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|err| format!("error.store.download_failed: {err}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take((MAX_ARCHIVE_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("error.store.download_failed: {err}"))?;
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err("error.store.archive_too_large".to_string());
    }
    Ok(bytes)
}

fn registry_candidates(url: &str) -> Vec<String> {
    let mut candidates = vec![url.to_string()];
    if url == DEFAULT_REGISTRY_URL {
        candidates.push(LEGACY_REGISTRY_URL.to_string());
    }
    candidates
}

fn fetch_registry(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err("error.store.https_only".to_string());
    }
    let mut last_error = "error.store.fetch_failed".to_string();
    let mut saw_non_404_error = false;
    for candidate in registry_candidates(trimmed) {
        let response = match ureq::get(&candidate)
            .timeout(std::time::Duration::from_secs(15))
            .call()
        {
            Ok(response) => response,
            Err(ureq::Error::Status(404, _)) => continue,
            Err(error) => {
                saw_non_404_error = true;
                last_error = format!("error.store.fetch_failed: {error}");
                continue;
            }
        };
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take((MAX_REGISTRY_BYTES as u64) + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| format!("error.store.fetch_failed: {err}"))?;
        if bytes.len() > MAX_REGISTRY_BYTES {
            return Err("error.store.registry_too_large".to_string());
        }
        return String::from_utf8(bytes)
            .map_err(|err| format!("error.store.fetch_failed: {err}"));
    }
    Err(fetch_failure(saw_non_404_error, last_error))
}

fn fetch_failure(saw_non_404_error: bool, last_error: String) -> String {
    if saw_non_404_error {
        last_error
    } else {
        "error.store.registry_not_found".to_string()
    }
}

#[tauri::command]
pub async fn store_fetch_registry(url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || fetch_registry(&url))
        .await
        .map_err(|_| "error.store.fetch_failed".to_string())?
}

fn write_staging_archive(data_dir: &Path, url: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let staging = data_dir.join("plugin-staging");
    std::fs::create_dir_all(&staging)
        .map_err(|err| format!("error.store.install_failed: {err}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let suffix = archive_suffix(url);
    let path = staging.join(format!("store-{}-{stamp}{suffix}", std::process::id()));
    std::fs::write(&path, bytes).map_err(|err| format!("error.store.install_failed: {err}"))?;
    Ok(path)
}

/// Downloads a verified extension archive from an allowlisted HTTPS host and
/// installs it into the local plugin registry.
#[tauri::command]
pub async fn store_install_remote(
    app: AppHandle,
    archive_url: String,
    expected_sha256: String,
    expected_size_bytes: usize,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = download_archive(&archive_url)?;
        verify_archive_bytes(&bytes, &expected_sha256, expected_size_bytes)
            .map_err(|err| err.to_string())?;
        let state = app.state::<AppState>();
        let temp_path = write_staging_archive(&state.data_dir, &archive_url, &bytes)?;
        let install_result = {
            let store = state
                .store
                .lock()
                .map_err(|_| "store is poisoned".to_string())?;
            let registry = Registry {
                store: &store,
                data: &state.data_dir,
            };
            registry
                .install_or_update(&temp_path)
                .map_err(|err| format!("error.store.install_failed: {err}"))
        };
        let _ = std::fs::remove_file(&temp_path);
        let plugin = install_result?;
        crate::plugin::refresh_plugin(&app, &plugin.id, Some(plugin.enabled))?;
        Ok(plugin.id)
    })
    .await
    .map_err(|_| "error.store.install_failed".to_string())?
}

#[tauri::command]
pub async fn store_uninstall_extension(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::plugin::refresh_plugin(&app, &id, None))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_suffix_handles_common_extensions_and_queries() {
        assert_eq!(
            archive_suffix("https://github.com/org/repo/releases/download/v1/ext.tar.gz?foo=bar"),
            ".tar.gz"
        );
        assert_eq!(archive_suffix("https://github.com/ext.tgz"), ".tar.gz");
        assert_eq!(archive_suffix("https://github.com/ext.tar"), ".tar");
        assert_eq!(archive_suffix("https://github.com/ext.zip?raw=1"), ".zip");
        assert_eq!(archive_suffix("https://github.com/ext.bin"), ".zip");
    }

    #[test]
    fn download_archive_rejects_disallowed_urls_before_connecting() {
        assert!(download_archive("http://github.com/ext.zip").is_err());
        assert!(download_archive("https://evil.example.com/ext.zip").is_err());
    }

    #[test]
    fn fetch_registry_rejects_non_https_urls_before_connecting() {
        assert_eq!(
            fetch_registry("http://example.com/registry.json"),
            Err("error.store.https_only".to_string())
        );
        assert_eq!(
            fetch_registry("   "),
            Err("error.store.https_only".to_string())
        );
    }

    #[test]
    fn default_registry_url_prefers_the_built_dist_index_and_falls_back_to_legacy_root() {
        let candidates = registry_candidates(DEFAULT_REGISTRY_URL);
        assert_eq!(candidates.len(), 2);
        assert_eq!(
            candidates[0],
            "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json"
        );
        assert_eq!(
            candidates[1],
            "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json"
        );
        assert_eq!(
            registry_candidates("https://example.com/custom.json"),
            vec!["https://example.com/custom.json".to_string()]
        );
    }

    #[test]
    fn unsigned_registry_is_rejected_only_when_signature_is_required() {
        let unsigned =
            r#"{"schemaVersion":1,"updatedAt":"2026-01-01T00:00:00Z","extensions":[]}"#;
        assert_eq!(
            verify_registry_with(unsigned, None, true),
            Err("error.store.signature_required".into())
        );
        assert_eq!(verify_registry_with(unsigned, None, false), Ok(()));
        assert_eq!(
            verify_registry_with(unsigned, Some(&[0u8; 32]), true),
            Err("error.store.signature_required".into())
        );
        let signed = r#"{"schemaVersion":1,"updatedAt":"2026-01-01T00:00:00Z","extensions":[],"signature":{"algorithm":"ed25519","keyId":"fixture","value":"AAAA"}}"#;
        assert_eq!(
            verify_registry_with(signed, None, true),
            Err("error.store.signature_unverified".into())
        );
        assert_eq!(
            verify_registry_with(signed, Some(&[0u8; 32]), true),
            Err("error.store.signature_invalid".into())
        );
    }

    #[test]
    fn production_registry_public_key_is_a_32_byte_ed25519_key() {
        let key = registry_public_key().expect("production public key");
        assert_eq!(key.len(), 32);
    }

    #[test]
    fn registry_fetch_reports_not_found_only_when_every_candidate_returned_404() {
        assert_eq!(
            fetch_failure(false, "error.store.fetch_failed".to_string()),
            "error.store.registry_not_found"
        );
        assert_eq!(
            fetch_failure(
                true,
                "error.store.fetch_failed: connection refused".to_string()
            ),
            "error.store.fetch_failed: connection refused"
        );
    }

    #[test]
    fn write_staging_archive_writes_expected_bytes_under_plugin_staging() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!("flickdash-store-cmd-test-{stamp}"));
        let path = write_staging_archive(&base, "https://github.com/demo.tar.gz", b"payload")
            .expect("staging write should succeed");
        assert!(path.starts_with(base.join("plugin-staging")));
        assert!(path.to_string_lossy().ends_with(".tar.gz"));
        assert_eq!(std::fs::read(&path).unwrap(), b"payload");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(base.join("plugin-staging"));
        let _ = std::fs::remove_dir(base);
    }

    #[test]
    fn installed_permission_metadata_reads_the_installed_manifest() {
        let dir = tempfile::tempdir().expect("tempdir");
        let plugin = dir.path().join("plugins/native-fixture");
        std::fs::create_dir_all(&plugin).unwrap();
        std::fs::write(
            plugin.join("package.json"),
            r#"{"name":"native-fixture","sdk":"@flickdash/api","permissions":["storage","network"],"network":["api.example.test"],"commands":[{"name":"run"}]}"#,
        )
        .unwrap();
        let (permissions, network) = installed_permission_metadata(dir.path(), "native-fixture");
        assert_eq!(
            permissions,
            Some(vec!["storage".to_string(), "network".to_string()])
        );
        assert_eq!(network, Some(vec!["api.example.test".to_string()]));
        assert_eq!(
            installed_permission_metadata(dir.path(), "missing"),
            (None, None)
        );
    }
}
