use std::path::{Path, PathBuf};
use std::process::Command;

use flickdash_core::registry::Registry;
use flickdash_core::store::Store;
use flickdash_core::store_registry::{
    parse_and_validate_registry, verify_archive_bytes, DEFAULT_ALLOWED_HOSTS,
};
use serde_json::Value;

fn node() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("FLICKDASH_NODE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let probe = if cfg!(target_os = "windows") { "where" } else { "which" };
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
    let registry =
        parse_and_validate_registry(registry_json.as_bytes(), DEFAULT_ALLOWED_HOSTS)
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
    let installed = installer
        .install_or_update(&archive_path)
        .expect("archive installs");
    assert_eq!(installed.id, "interop-fixture");
    assert_eq!(installed.version.as_deref(), Some("0.1.0"));
    assert!(
        data.join("plugins/interop-fixture/run.js").is_file(),
        "compiled command is extracted"
    );
}
