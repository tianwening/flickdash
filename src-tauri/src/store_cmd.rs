use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flickdash_core::manifest::ExtensionManifest;
use flickdash_core::registry::Registry;
use flickdash_core::store_registry::{
    filter_extensions, install_status, parse_and_validate_registry, signature_required,
    validate_archive_url, verify_archive_bytes, verify_registry_signature, SignatureStatus,
    StoreError, StoreExtension, StoreExtensionView, DEFAULT_ALLOWED_HOSTS, DEFAULT_REGISTRY_URL,
    LEGACY_REGISTRY_URL, MAX_ARCHIVE_BYTES, MAX_REGISTRY_BYTES,
};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::state::AppState;
use flickdash_core::store::Store;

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
    if registry_json.len() > MAX_REGISTRY_BYTES {
        return Err("error.store.registry_too_large".into());
    }
    verify_registry(registry_json)?;
    let registry = parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
        .map_err(|err| err.to_string())?;
    let installed = state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable")?
        .plugins()
        .map_err(|_| "error.store.fetch_failed")?;
    let matches = filter_extensions(&registry, query.unwrap_or(""), category, platform);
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
    let raw = if cfg!(debug_assertions) {
        std::env::var("FLICKDASH_REGISTRY_PUBLIC_KEY").ok()
    } else {
        None
    }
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
        Err(StoreError::SignatureKeyUnavailable) => Err("error.store.signature_unverified".into()),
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallRequest {
    registry_json: String,
    id: String,
    version: String,
    sha256: String,
    installed_version: Option<String>,
}

fn resolve_install(request: &InstallRequest) -> Result<StoreExtension, String> {
    if request.registry_json.len() > MAX_REGISTRY_BYTES {
        return Err("error.store.package_mismatch".into());
    }
    verify_registry_with(
        &request.registry_json,
        registry_public_key().as_deref(),
        true,
    )?;
    let registry =
        parse_and_validate_registry(request.registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
            .map_err(|_| "error.store.package_mismatch")?;
    registry
        .extensions
        .into_iter()
        .find(|ext| {
            !ext.yanked
                && ext.id == request.id
                && ext.version == request.version
                && ext.sha256 == request.sha256
                && ext.platforms.iter().any(|platform| {
                    platform.eq_ignore_ascii_case(
                        flickdash_core::manifest::Platform::current().manifest_name(),
                    )
                })
        })
        .ok_or_else(|| "error.store.package_mismatch".into())
}

#[tauri::command]
pub async fn store_verify_and_install_local(
    app: AppHandle,
    request: InstallRequest,
    archive_bytes: Vec<u8>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        install_archive(&app, request, Some(archive_bytes))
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
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .build()
        .get(url)
        .timeout(std::time::Duration::from_secs(30))
        .call()
        .map_err(|err| format!("error.store.download_failed: {err}"))?;
    if response.status() != 200 {
        return Err("error.store.download_failed".into());
    }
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
        return String::from_utf8(bytes).map_err(|err| format!("error.store.fetch_failed: {err}"));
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
    use std::io::Write;
    std::fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|_| "error.store.install_failed")?;
    Ok(path)
}

/// Downloads a verified extension archive from an allowlisted HTTPS host and
/// installs it into the local plugin registry.
#[tauri::command]
pub async fn store_install_remote(
    app: AppHandle,
    request: InstallRequest,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || install_archive(&app, request, None))
        .await
        .map_err(|_| "error.store.install_failed".to_string())?
}

fn install_archive(
    app: &AppHandle,
    request: InstallRequest,
    supplied: Option<Vec<u8>>,
) -> Result<String, String> {
    let expected = resolve_install(&request)?;
    let bytes = match supplied {
        Some(bytes) => bytes,
        None => download_archive(&expected.archive_url)?,
    };
    verify_archive_bytes(&bytes, &expected.sha256, expected.size_bytes as usize)
        .map_err(|_| "error.store.package_mismatch")?;
    let state = app.state::<AppState>();
    let path = write_staging_archive(&state.data_dir, &expected.archive_url, &bytes)?;
    let staged = Registry::stage_verified(&state.data_dir, &path, &expected);
    if path.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        let _ = std::fs::remove_file(&path);
    }
    let staged = staged.map_err(|_| "error.store.package_mismatch")?;
    let _operation = state
        .plugin_lifecycle
        .lock()
        .map_err(|_| "error.plugin.unavailable")?;
    let store = Store::open(&state.data_dir.join("flickdash.sqlite3"))
        .map_err(|_| "error.database.unavailable")?;
    let installed = store.plugins().map_err(|_| "error.database.unavailable")?;
    let (status, previous) = install_status(&expected, &installed);
    use flickdash_core::store_registry::InstallStatus;
    if previous != request.installed_version
        || status == InstallStatus::Installed
        || (status == InstallStatus::UpdateAvailable && previous.is_none())
    {
        return Err("error.store.package_mismatch".into());
    }
    crate::plugin::stop_sessions_of(app, &expected.id);
    let registry = Registry {
        store: &store,
        data: &state.data_dir,
    };
    let proof = staged.fingerprint().to_owned();
    let plugin = registry
        .commit_verified(staged)
        .map_err(|_| "error.store.install_failed")?;
    if cfg!(windows) {
        store
            .set_setting(&format!("verified.plugin.{}", plugin.id), &proof)
            .map_err(|_| "error.save_failed")?;
    }
    crate::plugin::refresh_locked(app, &plugin.id, Some(plugin.enabled))?;
    Ok(plugin.id)
}

#[tauri::command]
pub async fn store_uninstall_extension(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || crate::plugin::refresh_plugin(&app, &id, None))
        .await
        .map_err(|_| "error.plugin.unavailable".to_string())?
}

/// Headless end-to-end check of the published signed store. It drives the same
/// fetch / verify / download / install code paths the panel uses, so it only
/// runs when `FLICKDASH_SELFTEST_STORE` is set (the check needs network).
pub(crate) fn selftest_live_store(
    app: &AppHandle,
    receiver: &std::sync::mpsc::Receiver<flickdash_core::protocol::RuntimeMessage>,
    seen: &mut Vec<flickdash_core::protocol::RuntimeMessage>,
) -> Result<String, String> {
    use flickdash_core::model::PluginMode;
    use flickdash_core::protocol::RuntimeMessage;
    use serde_json::json;

    let registry_json = fetch_registry(DEFAULT_REGISTRY_URL)?;
    let matches = search_extensions(app, &registry_json, None, None, None)?;
    let view = matches
        .into_iter()
        .find(|row| row.extension.id == "hello-flickdash")
        .ok_or("store selftest: hello-flickdash is missing from the signed index")?;
    let extension = view.extension.clone();
    let request = InstallRequest {
        registry_json: registry_json.clone(),
        id: extension.id.clone(),
        version: extension.version.clone(),
        sha256: extension.sha256.clone(),
        installed_version: view.installed_version.clone(),
    };
    install_archive(app, request, None)?;
    crate::plugin::refresh_plugin(app, &extension.id, Some(true))?;
    let (entry, mode) = crate::selftest::plugin_entry(app, "plugin:hello-flickdash/hello")?;
    if mode != PluginMode::NoView {
        return Err("store selftest: hello-flickdash/hello should be a no-view command".into());
    }
    let state = app.state::<AppState>();
    let session = state
        .plugin_host
        .start_session(
            &state,
            &extension.id,
            &entry,
            PluginMode::NoView,
            json!({ "launchType": "userInitiated", "arguments": {} }),
        )
        .map_err(|error| error.to_string())?;
    if let Err(error) = crate::selftest::wait_for(
        receiver,
        seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::HostCall { api, method, args, .. }
                    if api == "System"
                        && method == "showHud"
                        && args
                            .first()
                            .and_then(|value| value.get("title"))
                            .and_then(|value| value.as_str())
                            == Some("Hello from Flickdash Store!")
            )
        },
        "the greeting from the installed store extension",
    ) {
        let recent = seen
            .iter()
            .rev()
            .take(4)
            .map(|message| format!("{message:?}"))
            .collect::<Vec<_>>()
            .join(" | ");
        return Err(format!("{error} (recent: {recent})"));
    }
    crate::selftest::wait_for(
        receiver,
        seen,
        |message| {
            matches!(
                message,
                RuntimeMessage::Finished { session_id } if session_id == &session
            )
        },
        "the completion of the store extension command",
    )?;
    crate::plugin::refresh_plugin(app, &extension.id, None)?;
    if crate::selftest::plugin_entry(app, "plugin:hello-flickdash/hello").is_ok()
        || state.data_dir.join("plugins").join(&extension.id).exists()
    {
        return Err("store selftest: uninstall left files or commands behind".into());
    }
    Ok(format!(
        "signed store live chain verified: {} {}",
        extension.id, extension.version
    ))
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
        let unsigned = r#"{"schemaVersion":1,"updatedAt":"2026-01-01T00:00:00Z","extensions":[]}"#;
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

    #[test]
    #[ignore = "live network: fetches the published signed registry from GitHub"]
    fn live_signed_registry_fetch_verify_install_and_uninstall() {
        let registry_json = fetch_registry(DEFAULT_REGISTRY_URL).expect("fetch published registry");
        verify_registry(&registry_json).expect("published registry passes production signature");
        let registry = parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
            .expect("published registry parses");
        let extension = registry
            .extensions
            .iter()
            .find(|entry| entry.id == "hello-flickdash")
            .expect("hello-flickdash is published")
            .clone();

        let archive = download_archive(&extension.archive_url).expect("download published archive");
        verify_archive_bytes(&archive, &extension.sha256, extension.size_bytes as usize)
            .expect("archive digest matches the signed entry");

        let mut truncated = archive.clone();
        truncated.pop();
        assert!(
            verify_archive_bytes(&truncated, &extension.sha256, extension.size_bytes as usize)
                .is_err(),
            "a truncated archive must be rejected"
        );

        let mut tampered_value: serde_json::Value =
            serde_json::from_str(&registry_json).expect("registry is json");
        tampered_value["extensions"][0]["name"] = serde_json::Value::String("Tampered".into());
        let tampered = serde_json::to_string(&tampered_value).expect("serialize tampered registry");
        assert_eq!(
            verify_registry(&tampered),
            Err("error.store.signature_invalid".to_string())
        );

        let mut unsigned_value = tampered_value.clone();
        unsigned_value
            .as_object_mut()
            .expect("registry is an object")
            .remove("signature");
        let unsigned = serde_json::to_string(&unsigned_value).expect("serialize unsigned registry");
        assert_eq!(
            verify_registry(&unsigned),
            Err("error.store.signature_required".to_string())
        );

        let scratch = tempfile::tempdir().expect("temp data dir");
        let data = scratch.path();
        let archive_path = data.join("hello-flickdash.zip");
        std::fs::write(&archive_path, &archive).expect("write archive");
        let store = Store::open(&data.join("flickdash.sqlite3")).expect("open store database");
        let installed_plugins = Registry {
            store: &store,
            data,
        };
        let staged = Registry::stage_verified(data, &archive_path, &extension)
            .expect("stage verified package");
        let installed = installed_plugins
            .commit_verified(staged)
            .expect("commit verified package");
        assert_eq!(installed.id, "hello-flickdash");
        assert_eq!(
            installed.version.as_deref(),
            Some(extension.version.as_str())
        );
        assert!(data.join("plugins/hello-flickdash/package.json").is_file());
        assert_eq!(
            store.plugins().expect("list plugins").len(),
            1,
            "installed plugin is recorded"
        );
        assert_eq!(
            installed_permission_metadata(data, "hello-flickdash"),
            (Some(Vec::new()), Some(Vec::new())),
            "installed manifest exposes its declared permissions and network list"
        );

        installed_plugins
            .uninstall("hello-flickdash")
            .expect("uninstall verified package");
        assert!(store.plugins().expect("list plugins").is_empty());
        assert!(
            !data.join("plugins/hello-flickdash").exists(),
            "uninstall removes the plugin directory"
        );
    }
}
