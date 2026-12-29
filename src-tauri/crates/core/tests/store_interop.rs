use std::path::{Path, PathBuf};
use std::process::Command;

use flickdash_core::registry::Registry;
use flickdash_core::store::Store;
use flickdash_core::store_registry::{
    parse_and_validate_registry, verify_archive_bytes, verify_registry_signature, SignatureStatus,
    StoreError, DEFAULT_ALLOWED_HOSTS,
};
use serde_json::Value;

const FIXTURE_REGISTRY_SEED: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";
const FIXTURE_REGISTRY_PUBLIC_KEY: &str = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
const FIXTURE_BASE_URL: &str =
    "https://raw.githubusercontent.com/flickdash/extensions/main/archives/";

fn node() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FLICKDASH_NODE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let probe = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    let output = Command::new(probe).arg("node").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let path = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    path.is_file().then_some(path)
}

fn run_cli(node: &Path, cli: &Path, args: &[&str]) -> String {
    let output = Command::new(node)
        .arg(cli)
        .args(args)
        .output()
        .expect("run plugin cli");
    assert!(
        output.status.success(),
        "cli failed: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn repo_paths() -> Option<(PathBuf, PathBuf)> {
    let node = node()?;
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root");
    let cli = repo_root.join("cli/bin/flickdash-plugin.mjs");
    Some((node, cli))
}

fn target_scratch(prefix: &str) -> tempfile::TempDir {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root");
    let target = repo_root.join("src-tauri/target");
    std::fs::create_dir_all(&target).expect("target dir");
    tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(&target)
        .expect("scratch dir")
}

#[allow(clippy::too_many_arguments)]
fn create_fixture(
    node: &Path,
    cli: &Path,
    project_dir: &Path,
    id: &str,
    version: &str,
    permissions: &[&str],
    network: &[&str],
) -> (PathBuf, Value) {
    std::fs::create_dir_all(project_dir.parent().expect("parent")).expect("parent dir");
    let project_text = project_dir.to_string_lossy().to_string();
    run_cli(
        node,
        cli,
        &[
            "create",
            &project_text,
            "--template",
            "no-view",
            "--id",
            id,
            "--title",
            "Interop Fixture",
            "--command",
            "run",
            "--author",
            "Fixture Author",
        ],
    );
    let manifest_path = project_dir.join("package.json");
    let mut manifest: Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    manifest["version"] = Value::String(version.to_string());
    manifest["permissions"] = serde_json::json!(permissions);
    manifest["network"] = serde_json::json!(network);
    std::fs::write(
        &manifest_path,
        serde_json::to_vec_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let release = project_dir.join("release");
    let release_text = release.to_string_lossy().to_string();
    run_cli(
        node,
        cli,
        &[
            "package",
            &project_text,
            "--release-dir",
            &release_text,
            "--base-url",
            FIXTURE_BASE_URL,
        ],
    );
    let metadata: Value = serde_json::from_slice(
        &std::fs::read(release.join(format!("{id}-{version}.json"))).expect("metadata"),
    )
    .expect("metadata json");
    (release.join(format!("{id}-{version}.zip")), metadata)
}

#[test]
fn cli_archive_and_registry_entry_install_through_rust_store_contract() {
    let Some(node) = node() else {
        return;
    };
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("repo root");
    let cli = repo_root.join("cli/bin/flickdash-plugin.mjs");
    let target = repo_root.join("src-tauri/target");
    std::fs::create_dir_all(&target).expect("target dir");
    let scratch = tempfile::Builder::new()
        .prefix("store-interop-")
        .tempdir_in(&target)
        .expect("scratch dir");
    let destination = scratch.path().join("interop-fixture");
    let destination_text = destination.to_string_lossy().to_string();
    let release = destination.join("release");
    let release_text = release.to_string_lossy().to_string();

    run_cli(
        &node,
        &cli,
        &[
            "create",
            &destination_text,
            "--template",
            "no-view",
            "--id",
            "interop-fixture",
            "--title",
            "Interop Fixture",
            "--command",
            "run",
            "--author",
            "Fixture Author",
        ],
    );
    run_cli(
        &node,
        &cli,
        &[
            "package",
            &destination_text,
            "--release-dir",
            &release_text,
            "--base-url",
            "https://raw.githubusercontent.com/flickdash/extensions/main/archives/",
        ],
    );

    let metadata: Value = serde_json::from_slice(
        &std::fs::read(release.join("interop-fixture-0.1.0.json")).expect("metadata"),
    )
    .expect("metadata json");
    let entry = metadata.get("extension").cloned().expect("registry entry");
    let registry_json = serde_json::json!({
        "schemaVersion": 1,
        "updatedAt": "2026-01-01T00:00:00Z",
        "extensions": [entry],
    })
    .to_string();
    let registry = parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
        .expect("registry validates");
    assert_eq!(registry.extensions.len(), 1);
    let extension = &registry.extensions[0];
    assert_eq!(extension.id, "interop-fixture");
    assert_eq!(extension.sdk.as_deref(), Some("@flickdash/api"));
    assert!(extension.permissions.as_deref().unwrap_or(&[]).is_empty());
    assert!(extension.network.as_deref().unwrap_or(&[]).is_empty());

    let archive_path = release.join("interop-fixture-0.1.0.zip");
    let bytes = std::fs::read(&archive_path).expect("archive bytes");
    assert_eq!(bytes.len() as u64, extension.size_bytes);
    verify_archive_bytes(&bytes, &extension.sha256, extension.size_bytes as usize)
        .expect("archive verifies");
    let mut tampered = bytes.clone();
    if let Some(first) = tampered.first_mut() {
        *first ^= 0xff;
    }
    assert!(
        verify_archive_bytes(&tampered, &extension.sha256, extension.size_bytes as usize).is_err(),
        "a modified archive must be rejected"
    );

    let data = scratch.path().join("data");
    std::fs::create_dir_all(&data).expect("data dir");
    let store = Store::open_in_memory().expect("store");
    let installer = Registry {
        store: &store,
        data: &data,
    };
    let staged = Registry::stage_verified(&data, &archive_path, extension)
        .expect("signed metadata matches archive");
    let installed = installer.commit_verified(staged).expect("archive installs");
    assert_eq!(installed.id, "interop-fixture");
    assert_eq!(installed.version.as_deref(), Some("0.1.0"));
    assert!(
        data.join("plugins/interop-fixture/run.js").is_file(),
        "compiled command is extracted"
    );
}

#[test]
fn cli_signs_registry_and_rust_verifies_the_same_canonical_payload() {
    use base64::Engine as _;

    let Some((node, cli)) = repo_paths() else {
        return;
    };
    let scratch = target_scratch("store-sign-");
    let registry_path = scratch.path().join("registry.json");
    // Deliberately unsorted keys plus non-ASCII text: canonicalization must
    // match Rust's `serde_json::Value` byte-for-byte.
    std::fs::write(
        &registry_path,
        r#"{"updatedAt":"2026-01-01T00:00:00Z","extensions":[{"name":"测试 Fixture","id":"fixture"}],"schemaVersion":1}"#,
    )
    .expect("registry fixture");
    let registry_text = registry_path.to_string_lossy().to_string();
    let output = Command::new(&node)
        .arg(&cli)
        .args(["sign", &registry_text, "--key-id", "fixture-key"])
        .env("FLICKDASH_REGISTRY_PRIVATE_KEY", FIXTURE_REGISTRY_SEED)
        .output()
        .expect("run sign command");
    assert!(
        output.status.success(),
        "sign failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let signed = std::fs::read_to_string(&registry_path).expect("signed registry");
    let public_key = base64::engine::general_purpose::STANDARD
        .decode(FIXTURE_REGISTRY_PUBLIC_KEY)
        .expect("fixture public key");
    assert_eq!(
        verify_registry_signature(signed.as_bytes(), Some(&public_key)).expect("verifies"),
        SignatureStatus::Verified("fixture-key".into())
    );

    let tampered = signed.replace("测试 Fixture", "篡改 Fixture");
    assert!(matches!(
        verify_registry_signature(tampered.as_bytes(), Some(&public_key)),
        Err(StoreError::InvalidSignature(_))
    ));
    assert!(matches!(
        verify_registry_signature(signed.as_bytes(), Some(&[0u8; 32])),
        Err(StoreError::InvalidSignature(_))
    ));
    assert!(matches!(
        verify_registry_signature(signed.as_bytes(), None),
        Err(StoreError::SignatureKeyUnavailable)
    ));
    assert_eq!(
        verify_registry_signature(
            r#"{"schemaVersion":1,"updatedAt":"t","extensions":[]}"#.as_bytes(),
            Some(&public_key)
        )
        .expect("unsigned registry is reported as unsigned"),
        SignatureStatus::Unsigned
    );
}

#[test]
fn cli_packaged_update_preserves_revoked_permissions_and_rolls_back_tampered_archives() {
    let Some((node, cli)) = repo_paths() else {
        return;
    };
    let scratch = target_scratch("store-update-");
    let v1_dir = scratch.path().join("v1/interop-update");
    let (v1_zip, v1_metadata) = create_fixture(
        &node,
        &cli,
        &v1_dir,
        "interop-update",
        "0.1.0",
        &["storage", "open"],
        &[],
    );
    let v2_dir = scratch.path().join("v2/interop-update");
    let (v2_zip, v2_metadata) = create_fixture(
        &node,
        &cli,
        &v2_dir,
        "interop-update",
        "0.2.0",
        &["storage", "open", "selection.read"],
        &[],
    );

    let data = scratch.path().join("data");
    std::fs::create_dir_all(&data).expect("data dir");
    let store = Store::open_in_memory().expect("store");
    let installer = Registry {
        store: &store,
        data: &data,
    };

    let v1_entry = serde_json::from_value(v1_metadata["extension"].clone()).unwrap();
    let staged = Registry::stage_verified(&data, &v1_zip, &v1_entry).unwrap();
    let installed = installer.commit_verified(staged).expect("v1 installs");
    assert_eq!(installed.version.as_deref(), Some("0.1.0"));
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "storage")
            .unwrap(),
        Some(true)
    );
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "open")
            .unwrap(),
        Some(true)
    );
    assert!(store
        .set_plugin_permission("interop-update", "open", false)
        .unwrap());

    let v2_entry = serde_json::from_value(v2_metadata["extension"].clone()).unwrap();
    assert!(Registry::stage_verified(&data, &v2_zip, &v1_entry).is_err());
    let staged = Registry::stage_verified(&data, &v2_zip, &v2_entry).unwrap();
    let updated = installer.commit_verified(staged).expect("v2 updates");
    assert_eq!(updated.version.as_deref(), Some("0.2.0"));
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "storage")
            .unwrap(),
        Some(true),
        "existing grants stay granted across an update"
    );
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "open")
            .unwrap(),
        Some(false),
        "a revoked permission stays revoked across an update"
    );
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "selection.read")
            .unwrap(),
        Some(false),
        "a newly added permission starts ungranted until confirmed"
    );

    // A tampered v2 archive fails digest verification; the client never hands
    // it to the installer. A truncated archive fails install itself. Neither
    // may disturb the installed 0.2.0 state.
    let original_bytes = std::fs::read(&v2_zip).expect("v2 bytes");
    let entry = &v2_metadata["extension"];
    let expected_sha = entry["sha256"].as_str().expect("sha256");
    let expected_size = entry["sizeBytes"].as_u64().expect("sizeBytes") as usize;
    let mut tampered = original_bytes.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0xff;
    assert!(verify_archive_bytes(&tampered, expected_sha, expected_size).is_err());
    let truncated_path = v2_dir.join("truncated.zip");
    std::fs::write(&truncated_path, &original_bytes[..original_bytes.len() / 2])
        .expect("truncated archive");
    assert!(installer.install_or_update(&truncated_path).is_err());
    let plugins = store.plugins().unwrap();
    let remaining = plugins
        .iter()
        .find(|plugin| plugin.id == "interop-update")
        .expect("old version still installed");
    assert_eq!(remaining.version.as_deref(), Some("0.2.0"));
    assert!(data.join("plugins/interop-update/run.js").is_file());
    assert_eq!(
        store
            .plugin_permission_allowed("interop-update", "open")
            .unwrap(),
        Some(false)
    );

    installer
        .uninstall("interop-update")
        .expect("uninstall succeeds");
    assert!(store.plugins().unwrap().is_empty());
    assert!(
        !data.join("plugins/interop-update").exists(),
        "plugin directory is archived away"
    );
    assert!(store
        .plugin_permissions("interop-update")
        .unwrap()
        .is_empty());
}
