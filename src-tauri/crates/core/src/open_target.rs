//! Rules for the targets the host opens on behalf of a plugin.
//!
//! `System.open` is forwarded to the operating system, where a bare string is
//! interpreted as a path (`NSWorkspace` falls back to `fileURLWithPath`) or as
//! a shell verb (`ShellExecuteW`). An extension running in the sidecar could
//! therefore execute `whoami` or read `file:///etc/passwd` unless the target is
//! checked here first. Only web links and mail links are accepted by
//! [`validate_target`], which mirrors the rules used for user defined quick
//! links in [`crate::link`].
//!
//! Local files are rejected by default. [`validate_local_target`] is the single
//! controlled entry point for them and is documented separately.

use crate::link::{self, LinkError};

/// Error returned when a host open target is not acceptable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenTargetError {
    #[error("error.target.empty")]
    Empty,
    #[error("error.target.too_long")]
    TooLong,
    #[error("error.target.invalid_chars")]
    IllegalCharacter,
    #[error("error.target.invalid_scheme")]
    UnsupportedScheme,
    #[error("error.target.invalid_recipient")]
    InvalidRecipient,
    #[error("error.target.not_absolute")]
    NotAbsolute,
    #[error("error.target.parent_traversal")]
    ParentSegment,
    #[error("error.target.credentials")]
    CredentialsNotAllowed,
    #[error("{0}")]
    Web(LinkError),
    #[error("error.target.open_failed: {0}")]
    OpenFailed(String),
}

/// The maximum length of a target handed to the operating system.
pub const MAX_TARGET_LENGTH: usize = 2048;

/// The maximum length of a local path handed to the operating system.
pub const MAX_PATH_LENGTH: usize = 1024;

/// The schemes [`validate_target`] accepts.
pub const ALLOWED_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// Checks a target coming from a plugin and returns the normalized value that
/// should be handed to the operating system.
///
/// Anything that is not a web or mail link is refused, including `file:` URLs
/// and bare paths: both would let an extension open or execute an arbitrary
/// local target. Use [`validate_local_target`] for the deliberate local case.
pub fn validate_target(target: &str) -> Result<String, OpenTargetError> {
    let trimmed = target.trim();
    check_characters(trimmed, MAX_TARGET_LENGTH)?;
    let Some(scheme) = scheme_of(trimmed) else {
        return Err(OpenTargetError::UnsupportedScheme);
    };
    let scheme = scheme.to_ascii_lowercase();
    if !ALLOWED_SCHEMES.contains(&scheme.as_str()) {
        return Err(OpenTargetError::UnsupportedScheme);
    }
    if scheme == "mailto" {
        return validate_mailto(trimmed);
    }
    link::validate_target(trimmed).map_err(OpenTargetError::Web)
}

/// True when the target passes [`validate_target`].
pub fn is_valid(target: &str) -> bool {
    validate_target(target).is_ok()
}

/// Controlled entry point for opening a local file or application.
///
/// Raycast extensions pass file system paths to `open()` as well as URLs, so
/// the host may eventually need this. It is kept separate from
/// [`validate_target`] on purpose: a caller has to opt in by name and record
/// why it needs a local target, and the plugin capability never reaches this
/// branch. The rules are deliberately narrow:
///
/// * the path has to be absolute (POSIX `/…`, Windows `C:\…` or UNC `\\…`);
/// * it may not carry a URL scheme, so `file:`, `javascript:` and `raycast:`
///   are all refused here;
/// * it may not contain control characters or a `..` segment;
/// * it may not contain credentials (`@`), which keeps a user name or secret
///   out of the path that is logged and shown in the interface.
pub fn validate_local_target(target: &str) -> Result<String, OpenTargetError> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(OpenTargetError::Empty);
    }
    if trimmed.len() > MAX_PATH_LENGTH {
        return Err(OpenTargetError::TooLong);
    }
    if trimmed.chars().any(|value| value.is_control()) {
        return Err(OpenTargetError::IllegalCharacter);
    }
    if trimmed.contains('@') {
        return Err(OpenTargetError::CredentialsNotAllowed);
    }
    if scheme_of(trimmed).is_some() {
        return Err(OpenTargetError::UnsupportedScheme);
    }
    if !is_absolute_path(trimmed) {
        return Err(OpenTargetError::NotAbsolute);
    }
    if has_parent_segment(trimmed) {
        return Err(OpenTargetError::ParentSegment);
    }
    Ok(trimmed.to_string())
}

/// True when the path passes [`validate_local_target`].
pub fn is_valid_local(target: &str) -> bool {
    validate_local_target(target).is_ok()
}

/// Validates the target and hands it to the opener.
///
/// The opener is only called for a valid target, so a rejected value can never
/// reach the operating system.
pub fn open_validated<E, F>(target: &str, open: F) -> Result<(), OpenTargetError>
where
    F: FnOnce(&str) -> Result<(), E>,
    E: std::fmt::Display,
{
    let normalized = validate_target(target)?;
    open(&normalized).map_err(|error| OpenTargetError::OpenFailed(error.to_string()))
}

/// The local counterpart of [`open_validated`]; see [`validate_local_target`]
/// for why this entry point exists.
pub fn open_local_validated<E, F>(target: &str, open: F) -> Result<(), OpenTargetError>
where
    F: FnOnce(&str) -> Result<(), E>,
    E: std::fmt::Display,
{
    let normalized = validate_local_target(target)?;
    open(&normalized).map_err(|error| OpenTargetError::OpenFailed(error.to_string()))
}

/// Rejects an empty, over long or badly encoded target before the scheme is
/// looked at. Whitespace inside the value is refused, so a target cannot be
/// smuggled past the checks with a trailing newline.
fn check_characters(trimmed: &str, max: usize) -> Result<(), OpenTargetError> {
    if trimmed.is_empty() {
        return Err(OpenTargetError::Empty);
    }
    if trimmed.len() > max {
        return Err(OpenTargetError::TooLong);
    }
    if trimmed
        .chars()
        .any(|value| value.is_whitespace() || value.is_control())
    {
        return Err(OpenTargetError::IllegalCharacter);
    }
    Ok(())
}

/// Returns the scheme of a URL, or `None` when the value has no scheme at all.
/// A single letter before the colon is a Windows drive letter, not a scheme.
fn scheme_of(target: &str) -> Option<&str> {
    for (index, value) in target.char_indices() {
        if value == ':' {
            let scheme = &target[..index];
            return if scheme.len() > 1 { Some(scheme) } else { None };
        }
        if value == '/' {
            return None;
        }
        if !(value.is_ascii_alphanumeric() || value == '+' || value == '-' || value == '.') {
            return None;
        }
    }
    None
}

/// Accepts `mailto:` with at least one recipient and without an authority.
fn validate_mailto(target: &str) -> Result<String, OpenTargetError> {
    let rest = target
        .split_once(':')
        .map(|(_, value)| value)
        .unwrap_or_default();
    if rest.is_empty() || rest.starts_with('/') {
        return Err(OpenTargetError::InvalidRecipient);
    }
    let recipients = rest.split_once('?').map(|(value, _)| value).unwrap_or(rest);
    if recipients.is_empty()
        || recipients
            .split(',')
            .any(|value| value.is_empty() || !value.contains('@'))
    {
        return Err(OpenTargetError::InvalidRecipient);
    }
    Ok(target.to_string())
}

/// True for a POSIX root, a Windows drive or a UNC share.
fn is_absolute_path(target: &str) -> bool {
    if target.starts_with('/') {
        return true;
    }
    let bytes = target.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return bytes[2] == b'\\' || bytes[2] == b'/';
    }
    target.starts_with("\\\\")
}

/// True when any `.` or `..` segment could escape the given directory.
fn has_parent_segment(target: &str) -> bool {
    target
        .split(['/', '\\'])
        .any(|segment| segment == ".." || segment == ".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_web_and_mail_targets() {
        assert_eq!(
            validate_target("https://example.com").unwrap(),
            "https://example.com"
        );
        assert_eq!(
            validate_target("  http://example.com/path?q=1  ").unwrap(),
            "http://example.com/path?q=1"
        );
        assert_eq!(
            validate_target("HTTPS://Example.com").unwrap(),
            "https://Example.com"
        );
        assert_eq!(validate_target("mailto:a@b.c").unwrap(), "mailto:a@b.c");
        assert_eq!(
            validate_target("mailto:a@b.c,x@y.z?subject=hi").unwrap(),
            "mailto:a@b.c,x@y.z?subject=hi"
        );
    }

    #[test]
    fn rejects_bare_paths_and_executables() {
        assert_eq!(
            validate_target("whoami"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("C:\\Windows\\System32\\calc.exe"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("/Applications/Safari.app"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("cmd /c whoami"),
            Err(OpenTargetError::IllegalCharacter)
        );
    }

    #[test]
    fn rejects_unsupported_schemes() {
        assert_eq!(
            validate_target("file:///etc/passwd"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("javascript:alert(1)"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("ftp://example.com"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("raycast://extensions/x"),
            Err(OpenTargetError::UnsupportedScheme)
        );
    }

    #[test]
    fn rejects_empty_control_and_over_long_targets() {
        assert_eq!(validate_target(""), Err(OpenTargetError::Empty));
        assert_eq!(validate_target("   "), Err(OpenTargetError::Empty));
        assert_eq!(
            validate_target("https://exam\u{7f}ple.com"),
            Err(OpenTargetError::IllegalCharacter)
        );
        assert_eq!(
            validate_target("https://example.com\n"),
            Ok("https://example.com".to_string())
        );
        assert_eq!(
            validate_target(&format!(
                "https://example.com/{}",
                "a".repeat(MAX_TARGET_LENGTH)
            )),
            Err(OpenTargetError::TooLong)
        );
    }

    #[test]
    fn rejects_malformed_mail_targets() {
        assert_eq!(
            validate_target("mailto:"),
            Err(OpenTargetError::InvalidRecipient)
        );
        assert_eq!(
            validate_target("mailto://a@b.c"),
            Err(OpenTargetError::InvalidRecipient)
        );
        assert_eq!(
            validate_target("mailto:not-an-address"),
            Err(OpenTargetError::InvalidRecipient)
        );
    }

    #[test]
    fn reuses_the_quick_link_rules_for_web_targets() {
        assert_eq!(
            validate_target("https://"),
            Err(OpenTargetError::Web(LinkError::MissingHost))
        );
        assert_eq!(
            validate_target("https://user:synthetic-token@example.com"),
            Err(OpenTargetError::Web(LinkError::CredentialsNotAllowed))
        );
        assert_eq!(
            validate_target("https://example.com:70000"),
            Err(OpenTargetError::Web(LinkError::InvalidPort))
        );
    }

    #[test]
    fn the_local_entry_point_only_accepts_plain_absolute_paths() {
        assert_eq!(
            validate_local_target("/Applications/Safari.app").unwrap(),
            "/Applications/Safari.app"
        );
        assert_eq!(
            validate_local_target("C:\\Program Files\\App\\app.exe").unwrap(),
            "C:\\Program Files\\App\\app.exe"
        );
        assert_eq!(
            validate_local_target("\\\\share\\folder\\file.txt").unwrap(),
            "\\\\share\\folder\\file.txt"
        );
        assert_eq!(
            validate_local_target("whoami"),
            Err(OpenTargetError::NotAbsolute)
        );
        assert_eq!(
            validate_local_target("file:///etc/passwd"),
            Err(OpenTargetError::UnsupportedScheme)
        );
        assert_eq!(
            validate_local_target("/tmp/../etc/passwd"),
            Err(OpenTargetError::ParentSegment)
        );
        assert_eq!(
            validate_local_target("/tmp/user:secret@host/file.txt"),
            Err(OpenTargetError::CredentialsNotAllowed)
        );
        assert_eq!(
            validate_local_target("/tmp/bad\u{0007}name"),
            Err(OpenTargetError::IllegalCharacter)
        );
        assert_eq!(
            validate_local_target(&format!("/tmp/{}", "a".repeat(MAX_PATH_LENGTH))),
            Err(OpenTargetError::TooLong)
        );
        assert!(!is_valid_local(""));
        assert!(!is_valid_local("relative/path.txt"));
    }

    #[test]
    fn an_invalid_target_never_reaches_the_opener() {
        let mut calls = 0usize;
        for rejected in [
            "whoami",
            "C:\\Windows\\System32\\calc.exe",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "",
            "https://exam\u{7f}ple.com",
        ] {
            let result = open_validated::<&str, _>(rejected, |_| {
                calls += 1;
                Ok(())
            });
            assert!(result.is_err(), "{rejected} must be rejected");
        }
        assert_eq!(calls, 0, "the opener must not be called");

        let result = open_validated::<&str, _>("https://example.com", |_| {
            calls += 1;
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(calls, 1);
    }

    #[test]
    fn an_invalid_local_target_never_reaches_the_opener() {
        let mut calls = 0usize;
        for rejected in ["whoami", "file:///etc/passwd", "../../etc/passwd"] {
            let result = open_local_validated::<&str, _>(rejected, |_| {
                calls += 1;
                Ok(())
            });
            assert!(result.is_err(), "{rejected} must be rejected");
        }
        assert_eq!(calls, 0, "the opener must not be called");
    }

    #[test]
    fn an_opener_failure_is_reported() {
        let result = open_validated::<&str, _>("https://example.com", |_| Err("boom"));
        assert_eq!(result, Err(OpenTargetError::OpenFailed("boom".to_string())));
    }

    #[test]
    fn is_valid_matches_validate_target() {
        assert!(is_valid("https://example.com"));
        assert!(is_valid("mailto:a@b.c"));
        assert!(!is_valid("whoami"));
        assert!(!is_valid("file:///etc/passwd"));
    }
}
