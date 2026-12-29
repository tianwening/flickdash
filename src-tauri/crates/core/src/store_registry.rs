use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::registry::Plugin;

pub const DEFAULT_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json";

/// Legacy root index path kept as a fetch fallback for the default registry.
pub const LEGACY_REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json";

pub const DEFAULT_ALLOWED_HOSTS: &[&str] = &[
    "raw.githubusercontent.com",
    "github.com",
    "objects.githubusercontent.com",
];

pub const MAX_REGISTRY_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_ARCHIVE_BYTES: usize = 16 * 1024 * 1024;
pub const SDK_NAME: &str = "@flickdash/api";

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StoreError {
    #[error("registry payload exceeds maximum size")]
    RegistryTooLarge,
    #[error("invalid registry json: {0}")]
    InvalidJson(String),
    #[error("unsupported schema version: {0}")]
    UnsupportedSchemaVersion(u32),
    #[error("invalid extension entry: {0}")]
    InvalidEntry(String),
    #[error("disallowed archive url: {0}")]
    DisallowedUrl(String),
    #[error("archive exceeds maximum size: {0} bytes")]
    ArchiveTooLarge(usize),
    #[error("archive size mismatch: expected {expected}, got {actual}")]
    SizeMismatch { expected: usize, actual: usize },
    #[error("archive sha256 mismatch: expected {expected}, got {actual}")]
    DigestMismatch { expected: String, actual: String },
    #[error("invalid registry signature: {0}")]
    InvalidSignature(String),
    #[error("registry signature key is unavailable")]
    SignatureKeyUnavailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoreRegistry {
    pub schema_version: u32,
    pub updated_at: String,
    pub extensions: Vec<StoreExtension>,
    #[serde(default)]
    pub signature: Option<RegistrySignature>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RegistrySignature {
    pub algorithm: String,
    pub key_id: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureStatus {
    Unsigned,
    Verified(String),
}

fn env_flag(value: Option<&str>) -> bool {
    matches!(
        value.map(|raw| raw.trim().to_ascii_lowercase()).as_deref(),
        Some("1" | "true" | "yes" | "on")
    )
}

/// Whether the store index must carry a valid Ed25519 signature.
///
/// Only debug builds may opt out for local fixtures. Development
/// builds can opt out explicitly. Otherwise a signature is required when
/// `FLICKDASH_REQUIRE_REGISTRY_SIGNATURE` is set, when a trusted public key is
/// compiled into the binary, or for release builds.
pub fn signature_required(
    require_env: Option<&str>,
    allow_unsigned_env: Option<&str>,
    has_trusted_public_key: bool,
    release_build: bool,
) -> bool {
    if !release_build && env_flag(allow_unsigned_env) {
        return false;
    }
    env_flag(require_env) || has_trusted_public_key || release_build
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoreExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: String,
    pub platforms: Vec<String>,
    pub categories: Vec<String>,
    pub license: String,
    pub archive_url: String,
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub sdk: Option<String>,
    #[serde(default)]
    pub permissions: Option<Vec<String>>,
    #[serde(default)]
    pub network: Option<Vec<String>>,
    #[serde(default)]
    pub yanked: bool,
    pub commands: Vec<StoreCommand>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoreCommand {
    pub name: String,
    pub title: String,
    pub mode: String,
    pub entry: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstallStatus {
    NotInstalled,
    Installed,
    UpdateAvailable,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StoreExtensionView {
    pub extension: StoreExtension,
    pub status: InstallStatus,
    pub installed_version: Option<String>,
    #[serde(default)]
    pub installed_permissions: Option<Vec<String>>,
    #[serde(default)]
    pub installed_network: Option<Vec<String>>,
}

fn is_valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

fn is_valid_sha256_hex(hex: &str) -> bool {
    hex.len() == 64
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn validate_archive_url(url: &str, allowed_hosts: &[&str]) -> Result<(), StoreError> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(StoreError::DisallowedUrl(url.to_owned()));
    };
    let host_port = rest.split('/').next().unwrap_or_default();
    let host = host_port.strip_suffix(":443").unwrap_or(host_port);
    if host.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        || !allowed_hosts
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(host))
    {
        return Err(StoreError::DisallowedUrl(url.to_owned()));
    }
    Ok(())
}

pub fn parse_and_validate_registry(
    raw: &[u8],
    allowed_hosts: &[&str],
) -> Result<StoreRegistry, StoreError> {
    if raw.len() > MAX_REGISTRY_BYTES {
        return Err(StoreError::RegistryTooLarge);
    }
    let registry: StoreRegistry =
        serde_json::from_slice(raw).map_err(|err| StoreError::InvalidJson(err.to_string()))?;

    if registry.schema_version != 1 {
        return Err(StoreError::UnsupportedSchemaVersion(
            registry.schema_version,
        ));
    }

    let mut seen_ids = std::collections::HashSet::new();
    for ext in &registry.extensions {
        if !is_valid_id(&ext.id) {
            return Err(StoreError::InvalidEntry(format!("invalid id: {}", ext.id)));
        }
        if !seen_ids.insert(ext.id.as_str()) {
            return Err(StoreError::InvalidEntry(format!(
                "duplicate id: {}",
                ext.id
            )));
        }
        if ext.name.trim().is_empty() || ext.version.trim().is_empty() {
            return Err(StoreError::InvalidEntry(format!(
                "empty name or version for {}",
                ext.id
            )));
        }
        if ext.platforms.is_empty() {
            return Err(StoreError::InvalidEntry(format!(
                "empty platforms for {}",
                ext.id
            )));
        }
        if ext.size_bytes == 0 || ext.size_bytes as usize > MAX_ARCHIVE_BYTES {
            return Err(StoreError::ArchiveTooLarge(ext.size_bytes as usize));
        }
        if !is_valid_sha256_hex(&ext.sha256) {
            return Err(StoreError::InvalidEntry(format!(
                "invalid sha256 for {}",
                ext.id
            )));
        }
        if ext.sdk.as_deref().is_some_and(|sdk| sdk != SDK_NAME) {
            return Err(StoreError::InvalidEntry(format!(
                "unsupported sdk for {}",
                ext.id
            )));
        }
        crate::permissions::validate_manifest_permissions(
            ext.permissions.as_deref(),
            ext.network.as_deref().unwrap_or(&[]),
        )
        .map_err(|reason| StoreError::InvalidEntry(format!("{}: {reason}", ext.id)))?;
        validate_archive_url(&ext.archive_url, allowed_hosts)?;
    }

    Ok(registry)
}

pub fn filter_extensions<'a>(
    registry: &'a StoreRegistry,
    query: &str,
    category: Option<&str>,
    platform: Option<&str>,
) -> Vec<&'a StoreExtension> {
    let q = query.trim().to_ascii_lowercase();
    registry
        .extensions
        .iter()
        .filter(|ext| {
            if ext.yanked {
                return false;
            }
            if let Some(plat) = platform.filter(|s| !s.is_empty()) {
                if !ext.platforms.iter().any(|p| p.eq_ignore_ascii_case(plat)) {
                    return false;
                }
            }
            if let Some(cat) = category.filter(|s| !s.is_empty()) {
                if !ext.categories.iter().any(|c| c.eq_ignore_ascii_case(cat)) {
                    return false;
                }
            }
            if q.is_empty() {
                return true;
            }
            ext.id.to_ascii_lowercase().contains(&q)
                || ext.name.to_ascii_lowercase().contains(&q)
                || ext.description.to_ascii_lowercase().contains(&q)
                || ext.author.to_ascii_lowercase().contains(&q)
                || ext
                    .commands
                    .iter()
                    .any(|cmd| cmd.title.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

pub fn install_status(
    ext: &StoreExtension,
    installed: &[Plugin],
) -> (InstallStatus, Option<String>) {
    match installed.iter().find(|p| p.id == ext.id) {
        None => (InstallStatus::NotInstalled, None),
        Some(plugin) => {
            let current = plugin.version.clone();
            let newer_available = match (
                current.as_deref().and_then(parse_semver),
                parse_semver(&ext.version),
            ) {
                (Some(installed), Some(remote)) => remote > installed,
                _ => current.as_deref() != Some(ext.version.as_str()),
            };
            if !newer_available {
                (InstallStatus::Installed, current)
            } else {
                (InstallStatus::UpdateAvailable, current)
            }
        }
    }
}

fn parse_semver(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.split(['-', '+']).next().unwrap_or(value);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Canonical bytes covered by a registry signature.
///
/// The signature covers the registry object without its top-level `signature`
/// property, serialized compactly with lexicographically sorted object keys
/// (`serde_json`'s default map ordering). The signing tool and this verifier
/// must use the same canonical form.
pub fn canonical_registry_payload(raw: &[u8]) -> Result<Vec<u8>, StoreError> {
    let mut value: serde_json::Value =
        serde_json::from_slice(raw).map_err(|err| StoreError::InvalidJson(err.to_string()))?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| StoreError::InvalidJson("registry root must be an object".into()))?;
    object.remove("signature");
    serde_json::to_vec(&value).map_err(|err| StoreError::InvalidJson(err.to_string()))
}

/// Verifies the optional detached Ed25519 signature of a registry index.
///
/// An unsigned registry returns [`SignatureStatus::Unsigned`]; whether that is
/// acceptable is decided by the caller (see [`signature_required`]). A registry
/// that carries a signature is rejected unless a trusted public key is supplied
/// and the signature verifies.
pub fn verify_registry_signature(
    raw: &[u8],
    public_key: Option<&[u8]>,
) -> Result<SignatureStatus, StoreError> {
    use base64::Engine as _;
    use ring::signature::{UnparsedPublicKey, ED25519};

    let value: serde_json::Value =
        serde_json::from_slice(raw).map_err(|err| StoreError::InvalidJson(err.to_string()))?;
    let Some(signature_value) = value.get("signature").filter(|item| !item.is_null()) else {
        return Ok(SignatureStatus::Unsigned);
    };
    let signature: RegistrySignature = serde_json::from_value(signature_value.clone())
        .map_err(|err| StoreError::InvalidSignature(err.to_string()))?;
    if signature.algorithm != "ed25519" {
        return Err(StoreError::InvalidSignature(format!(
            "unsupported algorithm {}",
            signature.algorithm
        )));
    }
    if signature.key_id.trim().is_empty() {
        return Err(StoreError::InvalidSignature("missing keyId".into()));
    }
    let key = public_key.ok_or(StoreError::SignatureKeyUnavailable)?;
    let signature_bytes = base64::engine::general_purpose::STANDARD
        .decode(signature.value.trim())
        .map_err(|_| StoreError::InvalidSignature("value is not base64".into()))?;
    if signature_bytes.len() != 64 || key.len() != 32 {
        return Err(StoreError::InvalidSignature(
            "invalid key or signature length".into(),
        ));
    }
    let payload = canonical_registry_payload(raw)?;
    UnparsedPublicKey::new(&ED25519, key)
        .verify(&payload, &signature_bytes)
        .map_err(|_| StoreError::InvalidSignature("signature mismatch".into()))?;
    Ok(SignatureStatus::Verified(signature.key_id))
}

pub fn verify_archive_bytes(
    bytes: &[u8],
    expected_sha256: &str,
    expected_size_bytes: usize,
) -> Result<(), StoreError> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(StoreError::ArchiveTooLarge(bytes.len()));
    }
    if bytes.len() != expected_size_bytes {
        return Err(StoreError::SizeMismatch {
            expected: expected_size_bytes,
            actual: bytes.len(),
        });
    }
    let actual = sha256_hex(bytes);
    if actual != expected_sha256 {
        return Err(StoreError::DigestMismatch {
            expected: expected_sha256.to_owned(),
            actual,
        });
    }
    Ok(())
}

// Pure-Rust SHA-256 (FIPS 180-4) to avoid extra offline Cargo dependencies.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (idx, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[idx] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for idx in 16..64 {
            let s0 =
                w[idx - 15].rotate_right(7) ^ w[idx - 15].rotate_right(18) ^ (w[idx - 15] >> 3);
            let s1 = w[idx - 2].rotate_right(17) ^ w[idx - 2].rotate_right(19) ^ (w[idx - 2] >> 10);
            w[idx] = w[idx - 16]
                .wrapping_add(s0)
                .wrapping_add(w[idx - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for idx in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[idx])
                .wrapping_add(w[idx]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_registry_json() -> String {
        let digest = sha256_hex(b"zip-bytes");
        serde_json::json!({
            "schemaVersion": 1,
            "updatedAt": "2026-12-23T00:00:00.000Z",
            "extensions": [
                {
                    "id": "hello-flickdash",
                    "name": "Hello Flickdash",
                    "version": "0.1.0",
                    "description": "Minimal example extension.",
                    "author": "Flickdash",
                    "platforms": ["macos", "windows"],
                    "categories": ["Utilities"],
                    "license": "MIT",
                    "archiveUrl": "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/archives/hello-flickdash-0.1.0.zip",
                    "sha256": digest,
                    "sizeBytes": 9,
                    "commands": [
                        { "name": "hello", "title": "Say Hello", "mode": "no-view", "entry": "dist/hello.js" }
                    ]
                }
            ]
        })
        .to_string()
    }

    #[test]
    fn parses_valid_registry_and_filters() {
        let raw = sample_registry_json();
        let registry = parse_and_validate_registry(raw.as_bytes(), DEFAULT_ALLOWED_HOSTS).unwrap();
        assert_eq!(registry.extensions.len(), 1);
        assert_eq!(
            filter_extensions(&registry, "hello", Some("Utilities"), Some("windows")).len(),
            1
        );
        assert_eq!(
            filter_extensions(&registry, "hello", Some("Other"), Some("windows")).len(),
            0
        );
    }

    #[test]
    fn rejects_disallowed_url_and_bad_digest() {
        let bad = sample_registry_json()
            .replace("https://raw.githubusercontent.com", "http://evil.example");
        assert!(matches!(
            parse_and_validate_registry(bad.as_bytes(), DEFAULT_ALLOWED_HOSTS),
            Err(StoreError::DisallowedUrl(_))
        ));

        let digest = sha256_hex(b"zip-bytes");
        assert!(verify_archive_bytes(b"zip-bytes", &digest, 9).is_ok());
        assert!(matches!(
            verify_archive_bytes(b"tampered!", &digest, 9),
            Err(StoreError::DigestMismatch { .. })
        ));
    }

    #[test]
    fn computes_install_status_correctly() {
        let raw = sample_registry_json();
        let registry = parse_and_validate_registry(raw.as_bytes(), DEFAULT_ALLOWED_HOSTS).unwrap();
        let ext = &registry.extensions[0];
        assert_eq!(install_status(ext, &[]).0, InstallStatus::NotInstalled);
        assert_eq!(
            install_status(
                ext,
                &[Plugin {
                    id: "hello-flickdash".into(),
                    version: Some("0.1.0".into()),
                    enabled: true
                }]
            )
            .0,
            InstallStatus::Installed
        );
        assert_eq!(
            install_status(
                ext,
                &[Plugin {
                    id: "hello-flickdash".into(),
                    version: Some("0.0.9".into()),
                    enabled: true
                }]
            )
            .0,
            InstallStatus::UpdateAvailable
        );
        let same = parse_and_validate_registry(
            sample_registry_json()
                .replace("\"version\":\"0.1.0\"", "\"version\":\"1.2.0\"")
                .as_bytes(),
            DEFAULT_ALLOWED_HOSTS,
        )
        .unwrap();
        assert_eq!(
            install_status(
                &same.extensions[0],
                &[Plugin {
                    id: "hello-flickdash".into(),
                    version: Some("1.2.0".into()),
                    enabled: true
                }]
            )
            .0,
            InstallStatus::Installed
        );
        assert_eq!(
            install_status(
                &same.extensions[0],
                &[Plugin {
                    id: "hello-flickdash".into(),
                    version: Some("9.0.0".into()),
                    enabled: true
                }]
            )
            .0,
            InstallStatus::Installed,
            "a newer installed build is never offered a downgrade"
        );
    }

    #[test]
    fn accepts_sdk_permission_metadata_and_hides_yanked_entries() {
        let mut value: serde_json::Value = serde_json::from_str(&sample_registry_json()).unwrap();
        let entry = &mut value["extensions"][0];
        entry["sdk"] = serde_json::json!("@flickdash/api");
        entry["permissions"] = serde_json::json!(["clipboard.write", "network"]);
        entry["network"] = serde_json::json!(["api.example.com"]);
        entry["yanked"] = serde_json::json!(false);
        let raw = serde_json::to_string(&value).unwrap();
        let registry = parse_and_validate_registry(raw.as_bytes(), DEFAULT_ALLOWED_HOSTS).unwrap();
        assert_eq!(
            registry.extensions[0].permissions.as_deref(),
            Some(["clipboard.write".to_string(), "network".to_string()].as_slice())
        );
        assert_eq!(
            registry.extensions[0].network.as_deref(),
            Some(["api.example.com".to_string()].as_slice())
        );
        assert_eq!(filter_extensions(&registry, "", None, None).len(), 1);

        value["extensions"][0]["yanked"] = serde_json::json!(true);
        let yanked =
            parse_and_validate_registry(value.to_string().as_bytes(), DEFAULT_ALLOWED_HOSTS)
                .unwrap();
        assert_eq!(filter_extensions(&yanked, "", None, None).len(), 0);

        value["extensions"][0]["sdk"] = serde_json::json!("@raycast/api");
        assert!(matches!(
            parse_and_validate_registry(value.to_string().as_bytes(), DEFAULT_ALLOWED_HOSTS),
            Err(StoreError::InvalidEntry(_))
        ));
        value["extensions"][0]["sdk"] = serde_json::json!("@flickdash/api");
        value["extensions"][0]["permissions"] = serde_json::json!(["sudo.all"]);
        assert!(matches!(
            parse_and_validate_registry(value.to_string().as_bytes(), DEFAULT_ALLOWED_HOSTS),
            Err(StoreError::InvalidEntry(_))
        ));
    }

    #[test]
    fn verifies_an_optional_ed25519_registry_signature() {
        use base64::Engine as _;
        use ring::signature::KeyPair;

        let raw = sample_registry_json();
        let unsigned = parse_and_validate_registry(raw.as_bytes(), DEFAULT_ALLOWED_HOSTS).unwrap();
        assert_eq!(unsigned.signature, None);
        assert_eq!(
            verify_registry_signature(raw.as_bytes(), None).unwrap(),
            SignatureStatus::Unsigned
        );

        let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
        let canonical = serde_json::to_vec(&value).unwrap();
        assert_eq!(
            canonical_registry_payload(raw.as_bytes()).unwrap(),
            canonical
        );
        let keypair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        let signature = keypair.sign(&canonical);
        value.as_object_mut().unwrap().insert(
            "signature".into(),
            serde_json::json!({
                "algorithm": "ed25519",
                "keyId": "fixture-key",
                "value": base64::engine::general_purpose::STANDARD.encode(signature.as_ref()),
            }),
        );
        let signed = serde_json::to_vec(&value).unwrap();
        assert_eq!(
            verify_registry_signature(&signed, Some(keypair.public_key().as_ref())).unwrap(),
            SignatureStatus::Verified("fixture-key".into())
        );
        assert!(matches!(
            verify_registry_signature(&signed, Some(&[0u8; 32])),
            Err(StoreError::InvalidSignature(_))
        ));
        assert!(matches!(
            verify_registry_signature(&signed, None),
            Err(StoreError::SignatureKeyUnavailable)
        ));
        let tampered = String::from_utf8(signed)
            .unwrap()
            .replace("Hello Flickdash", "Tampered Flickdash");
        assert!(matches!(
            verify_registry_signature(tampered.as_bytes(), Some(keypair.public_key().as_ref())),
            Err(StoreError::InvalidSignature(_))
        ));
    }

    #[test]
    fn signature_policy_requires_a_key_in_release_and_allows_explicit_opt_out() {
        assert!(!signature_required(None, None, false, false));
        assert!(signature_required(Some("0"), Some("1"), true, true));
        assert!(!signature_required(Some("false"), None, false, false));
        assert!(signature_required(Some("1"), None, false, false));
        assert!(signature_required(Some("true"), Some("0"), false, false));
        assert!(signature_required(None, None, true, false));
        assert!(signature_required(None, None, false, true));
        assert!(signature_required(None, Some("true"), true, true));
        assert!(!signature_required(None, Some("true"), true, false));
    }

    #[test]
    fn default_registry_url_points_at_the_built_dist_index() {
        assert_eq!(
            DEFAULT_REGISTRY_URL,
            "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json"
        );
        assert_eq!(
            LEGACY_REGISTRY_URL,
            "https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json"
        );
    }
}
