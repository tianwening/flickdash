//! Plugin capability declarations and network destination authorization.
//!
//! A native SDK manifest is explicit: a missing `permissions` field means no
//! sensitive capability is granted. Pre-SDK Raycast-compatible manifests keep
//! their historical trusted behaviour for existing capabilities, but they do
//! not gain the new Network or Secrets APIs implicitly.

use std::collections::HashSet;

use crate::capabilities::Capability;
use crate::manifest::ExtensionManifest;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    ClipboardRead,
    ClipboardWrite,
    ClipboardPaste,
    SelectionRead,
    Storage,
    Open,
    Network,
    Secrets,
    OAuth,
    LaunchCommand,
    ApplicationsRead,
    Windows,
    BrowserTabs,
}

impl Permission {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value.trim() {
            "clipboard.read" => Self::ClipboardRead,
            "clipboard.write" => Self::ClipboardWrite,
            "clipboard.paste" => Self::ClipboardPaste,
            "selection.read" => Self::SelectionRead,
            "storage" => Self::Storage,
            "open" => Self::Open,
            "network" => Self::Network,
            "secrets" => Self::Secrets,
            "oauth" => Self::OAuth,
            "commands.launch" => Self::LaunchCommand,
            "applications.read" => Self::ApplicationsRead,
            "windows" => Self::Windows,
            "browser.tabs" => Self::BrowserTabs,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ClipboardRead => "clipboard.read",
            Self::ClipboardWrite => "clipboard.write",
            Self::ClipboardPaste => "clipboard.paste",
            Self::SelectionRead => "selection.read",
            Self::Storage => "storage",
            Self::Open => "open",
            Self::Network => "network",
            Self::Secrets => "secrets",
            Self::OAuth => "oauth",
            Self::LaunchCommand => "commands.launch",
            Self::ApplicationsRead => "applications.read",
            Self::Windows => "windows",
            Self::BrowserTabs => "browser.tabs",
        }
    }
}

pub fn requirement(capability: Capability) -> Option<Permission> {
    Some(match capability {
        Capability::ClipboardCopy | Capability::ClipboardClear => Permission::ClipboardWrite,
        Capability::ClipboardRead | Capability::ClipboardReadContents => Permission::ClipboardRead,
        Capability::ClipboardPaste => Permission::ClipboardPaste,
        Capability::OpenTarget => Permission::Open,
        Capability::StorageGet
        | Capability::StorageSet
        | Capability::StorageRemove
        | Capability::StorageAll => Permission::Storage,
        Capability::GetSelectedText | Capability::GetSelectedFinderItems => {
            Permission::SelectionRead
        }
        Capability::NetworkFetch => Permission::Network,
        Capability::SecretsGet
        | Capability::SecretsSet
        | Capability::SecretsDelete
        | Capability::SecretsList => Permission::Secrets,
        Capability::OAuthAuthorizationRequest
        | Capability::OAuthAuthorize
        | Capability::OAuthGetTokens
        | Capability::OAuthSetTokens
        | Capability::OAuthRemoveTokens => Permission::OAuth,
        Capability::LaunchCommand => Permission::LaunchCommand,
        Capability::GetApplications | Capability::GetFrontmostApplication => {
            Permission::ApplicationsRead
        }
        Capability::WindowManagementGetWindows
        | Capability::WindowManagementGetActiveWindow
        | Capability::WindowManagementSetWindowBounds
        | Capability::WindowManagementGetDesktops => Permission::Windows,
        Capability::BrowserExtensionGetTabs | Capability::BrowserExtensionGetFrontmostTab => {
            Permission::BrowserTabs
        }
        Capability::ShowToast
        | Capability::ShowHud
        | Capability::ConfirmAlert
        | Capability::CloseWindow
        | Capability::PopToRoot
        | Capability::OpenExtensionPreferences
        | Capability::OpenCommandPreferences
        | Capability::Log => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionError {
    Denied(Permission),
    NetworkDomain(String),
    InvalidNetworkUrl,
}

impl std::fmt::Display for PermissionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Denied(permission) => {
                write!(
                    formatter,
                    "error.permission.denied: {}",
                    permission.as_str()
                )
            }
            Self::NetworkDomain(host) => {
                write!(formatter, "error.permission.network_domain: {host}")
            }
            Self::InvalidNetworkUrl => write!(formatter, "error.network.invalid_url"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPolicy {
    explicit: bool,
    declared: HashSet<Permission>,
    network_hosts: Vec<String>,
}

impl PermissionPolicy {
    pub fn from_manifest(manifest: &ExtensionManifest) -> Self {
        let declared = manifest
            .permissions
            .as_ref()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| Permission::parse(item))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            explicit: manifest.sdk.is_some() || manifest.permissions.is_some(),
            declared,
            network_hosts: manifest.network.clone(),
        }
    }

    pub fn is_explicit(&self) -> bool {
        self.explicit
    }

    pub fn declares(&self, permission: Permission) -> bool {
        self.declared.contains(&permission)
    }

    pub fn declared_names(&self) -> Vec<&'static str> {
        let mut names: Vec<&'static str> = self.declared.iter().map(|item| item.as_str()).collect();
        names.sort_unstable();
        names
    }

    /// Checks the manifest declaration, before any per-install user grant.
    pub fn authorizes(
        &self,
        capability: Capability,
    ) -> Result<Option<Permission>, PermissionError> {
        let Some(required) = requirement(capability) else {
            return Ok(None);
        };
        if self.declared.contains(&required) {
            return Ok(Some(required));
        }
        // Existing Raycast-compatible fixtures came before the native SDK and
        // are trusted local code. They do not gain the new capabilities.
        if !self.explicit && !matches!(required, Permission::Network | Permission::Secrets) {
            return Ok(None);
        }
        Err(PermissionError::Denied(required))
    }

    pub fn authorizes_url(&self, url: &str) -> Result<(), PermissionError> {
        let host = https_host(url).ok_or(PermissionError::InvalidNetworkUrl)?;
        if self
            .network_hosts
            .iter()
            .any(|allowed| host_matches(&host, allowed))
        {
            Ok(())
        } else {
            Err(PermissionError::NetworkDomain(host))
        }
    }

    pub fn network_hosts(&self) -> &[String] {
        &self.network_hosts
    }
}

pub fn validate_manifest_permissions(
    permissions: Option<&[String]>,
    network: &[String],
) -> Result<(), String> {
    if let Some(permissions) = permissions {
        let mut seen = HashSet::new();
        for value in permissions {
            let permission =
                Permission::parse(value).ok_or_else(|| format!("unknown permission {value}"))?;
            if !seen.insert(permission) {
                return Err(format!("duplicate permission {value}"));
            }
        }
    }
    let mut seen_hosts = HashSet::new();
    for host in network {
        if !valid_network_pattern(host) {
            return Err(format!("invalid network host {host}"));
        }
        if !seen_hosts.insert(host.to_ascii_lowercase()) {
            return Err(format!("duplicate network host {host}"));
        }
    }
    Ok(())
}

pub fn valid_network_pattern(value: &str) -> bool {
    let host = value.strip_prefix("*.").unwrap_or(value);
    !host.is_empty()
        && host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        && (value.starts_with("*.") || !host.starts_with('*'))
}

pub fn https_host(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    if rest.is_empty()
        || rest
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '@' || ch == '\\')
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.starts_with(':') {
        return None;
    }
    let host = if let Some(stripped) = authority.strip_prefix('[') {
        let close = stripped.find(']')?;
        let host = &stripped[..close];
        let suffix = &stripped[close + 1..];
        if !suffix.is_empty() && !suffix.starts_with(':') {
            return None;
        }
        host
    } else {
        let mut parts = authority.split(':');
        let host = parts.next()?;
        if let Some(port) = parts.next() {
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
        }
        if parts.next().is_some() {
            return None;
        }
        host
    };
    if host.is_empty()
        || host.len() > 253
        || host
            .chars()
            .any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | ':')))
    {
        return None;
    }
    Some(host.trim_end_matches('.').to_ascii_lowercase())
}

pub fn host_matches(host: &str, allowed: &str) -> bool {
    let host = host.to_ascii_lowercase();
    let allowed = allowed.to_ascii_lowercase();
    if let Some(suffix) = allowed.strip_prefix("*.") {
        host.len() > suffix.len() + 1 && host.ends_with(&format!(".{suffix}"))
    } else {
        host == allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::ExtensionManifest;

    fn manifest(raw: &str) -> ExtensionManifest {
        ExtensionManifest::parse(raw).expect("manifest")
    }

    #[test]
    fn native_manifest_without_permissions_denies_sensitive_capabilities() {
        let policy = PermissionPolicy::from_manifest(&manifest(
            r#"{"name":"native","sdk":"@flickdash/api","commands":[{"name":"run"}]}"#,
        ));
        for capability in [
            Capability::ClipboardCopy,
            Capability::ClipboardRead,
            Capability::ClipboardPaste,
            Capability::StorageGet,
            Capability::GetSelectedText,
            Capability::OpenTarget,
            Capability::OAuthGetTokens,
        ] {
            assert!(matches!(
                policy.authorizes(capability),
                Err(PermissionError::Denied(_))
            ));
        }
        assert!(policy.authorizes(Capability::ShowHud).unwrap().is_none());
    }

    #[test]
    fn declared_permissions_allow_only_their_own_group() {
        let policy = PermissionPolicy::from_manifest(&manifest(
            r#"{"name":"native","sdk":"@flickdash/api","permissions":["clipboard.write","storage"],"commands":[{"name":"run"}]}"#,
        ));
        assert_eq!(
            policy.authorizes(Capability::ClipboardCopy).unwrap(),
            Some(Permission::ClipboardWrite)
        );
        assert!(policy.authorizes(Capability::StorageSet).is_ok());
        assert!(policy.authorizes(Capability::ClipboardPaste).is_err());
        assert!(policy.authorizes(Capability::GetSelectedText).is_err());
    }

    #[test]
    fn legacy_raycast_manifest_keeps_existing_capabilities_but_not_new_ones() {
        let policy = PermissionPolicy::from_manifest(&manifest(
            r#"{"name":"legacy","commands":[{"name":"run"}]}"#,
        ));
        assert!(policy.authorizes(Capability::ClipboardCopy).is_ok());
        assert!(policy.authorizes(Capability::OAuthGetTokens).is_ok());
        assert!(policy.authorizes(Capability::NetworkFetch).is_err());
        assert!(policy.authorizes(Capability::SecretsGet).is_err());
    }

    #[test]
    fn network_destinations_require_exact_or_explicit_wildcard_hosts() {
        let policy = PermissionPolicy::from_manifest(&manifest(
            r#"{"name":"native","sdk":"@flickdash/api","permissions":["network"],"network":["api.example.com","*.github.com"],"commands":[{"name":"run"}]}"#,
        ));
        assert!(policy.authorizes_url("https://api.example.com/v1").is_ok());
        assert!(policy
            .authorizes_url("https://api.github.com/repos")
            .is_ok());
        assert!(policy.authorizes_url("https://evil-example.com/").is_err());
        assert!(policy
            .authorizes_url("https://github.com.evil.test/")
            .is_err());
        assert!(policy.authorizes_url("http://api.example.com/").is_err());
        assert!(policy
            .authorizes_url("https://user@api.example.com/")
            .is_err());
        assert!(policy
            .authorizes_url("https://api.example.com:443/ok")
            .is_ok());
    }

    #[test]
    fn manifest_validation_rejects_duplicates_unknown_permissions_and_bad_hosts() {
        assert!(
            validate_manifest_permissions(Some(&["storage".into(), "storage".into()]), &[])
                .is_err()
        );
        assert!(validate_manifest_permissions(Some(&["everything".into()]), &[]).is_err());
        assert!(validate_manifest_permissions(None, &["https://api.example.com".into()]).is_err());
        assert!(validate_manifest_permissions(None, &["*.example.com".into()]).is_ok());
    }
}
