//! Validation for user defined quick links.
//!
//! Quick links are opened by the platform layer, so the target is checked
//! before it is stored, before it is loaded into the index and again right
//! before it is handed to the operating system. All three places use the
//! rules in this module, so a record that was written by an older version
//! cannot slip through when it is executed.
//!
//! Only web links are accepted: anything else (`file:`, `javascript:`, shell
//! fragments, …) would turn a shortcut into an arbitrary code execution
//! path. Credentials in the authority are rejected as well, because the
//! target is shown in the interface and written to the search index.

/// Error returned when a quick link target is not acceptable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    #[error("error.link.empty")]
    Empty,
    #[error("error.link.invalid_scheme")]
    UnsupportedScheme,
    #[error("error.link.missing_host")]
    MissingHost,
    #[error("error.link.invalid_chars")]
    IllegalCharacter,
    #[error("error.link.credentials")]
    CredentialsNotAllowed,
    #[error("error.link.invalid_port")]
    InvalidPort,
    #[error("error.link.invalid_host")]
    InvalidHost,
    #[error("error.link.open_failed: {0}")]
    OpenFailed(String),
}

/// The maximum length of a link target. Longer values are rejected before
/// they reach the system URL parser.
const MAX_TARGET_LENGTH: usize = 2048;

/// The schemes a quick link may use.
pub const ALLOWED_SCHEMES: [&str; 2] = ["http", "https"];

/// Checks a quick link target and returns the normalized value that should be
/// stored. The normalized value is the trimmed input with a lower-cased
/// scheme.
pub fn validate_target(target: &str) -> Result<String, LinkError> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err(LinkError::Empty);
    }
    if trimmed
        .chars()
        .any(|value| value.is_whitespace() || value.is_control())
    {
        return Err(LinkError::IllegalCharacter);
    }
    if trimmed.len() > MAX_TARGET_LENGTH {
        return Err(LinkError::IllegalCharacter);
    }

    let Some((scheme, rest)) = trimmed.split_once("://") else {
        return Err(LinkError::UnsupportedScheme);
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|value| value.is_ascii_alphanumeric() || matches!(value, '+' | '-' | '.'))
    {
        return Err(LinkError::UnsupportedScheme);
    }
    if !ALLOWED_SCHEMES.contains(&scheme.as_str()) {
        return Err(LinkError::UnsupportedScheme);
    }

    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return Err(LinkError::MissingHost);
    }
    // Credentials are never allowed: the target is displayed in the
    // interface and stored in the search index, so a password would leak
    // into the list, the history and the logs.
    if authority.contains('@') {
        return Err(LinkError::CredentialsNotAllowed);
    }

    let (host, port) = split_host_and_port(authority)?;
    if host.is_empty() {
        return Err(LinkError::MissingHost);
    }
    validate_host(&host)?;
    if let Some(port) = port {
        validate_port(port)?;
    }

    Ok(format!("{scheme}://{authority}{tail}"))
}

/// Splits an authority into its host and its optional port. The port is
/// returned as the raw text so an invalid port can be reported separately
/// from an invalid host.
fn split_host_and_port(authority: &str) -> Result<(String, Option<&str>), LinkError> {
    if let Some(rest) = authority.strip_prefix('[') {
        // IPv6 literal: `[::1]` or `[::1]:8080`.
        let Some(end) = rest.find(']') else {
            return Err(LinkError::InvalidHost);
        };
        let host = format!("[{}]", &rest[..end]);
        let remainder = &rest[end + 1..];
        if remainder.is_empty() {
            return Ok((host, None));
        }
        let Some(port) = remainder.strip_prefix(':') else {
            return Err(LinkError::InvalidHost);
        };
        return Ok((host, Some(port)));
    }

    match authority.rsplit_once(':') {
        Some((host, port)) => {
            if host.contains(':') {
                // More than one colon without brackets: not a valid host.
                return Err(LinkError::InvalidHost);
            }
            Ok((host.to_string(), Some(port)))
        }
        None => Ok((authority.to_string(), None)),
    }
}

/// Accepts a DNS name, an IP address or an IPv6 literal.
fn validate_host(host: &str) -> Result<(), LinkError> {
    if host.starts_with('[') {
        let inner = host
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .ok_or(LinkError::InvalidHost)?;
        return inner
            .parse::<std::net::Ipv6Addr>()
            .map(|_| ())
            .map_err(|_| LinkError::InvalidHost);
    }
    if host.is_empty() {
        return Err(LinkError::MissingHost);
    }
    if host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return Err(LinkError::InvalidHost);
    }
    if !host
        .chars()
        .all(|value| value.is_ascii_alphanumeric() || matches!(value, '-' | '.' | '_'))
    {
        return Err(LinkError::InvalidHost);
    }
    Ok(())
}

/// A port has to be a number between 1 and 65535.
fn validate_port(port: &str) -> Result<(), LinkError> {
    if port.is_empty() || !port.chars().all(|value| value.is_ascii_digit()) {
        return Err(LinkError::InvalidPort);
    }
    let value: u32 = port.parse().map_err(|_| LinkError::InvalidPort)?;
    if value == 0 || value > 65535 {
        return Err(LinkError::InvalidPort);
    }
    Ok(())
}

/// True when the target passes [`validate_target`].
pub fn is_valid(target: &str) -> bool {
    validate_target(target).is_ok()
}

/// Validates the target and hands it to the opener.
///
/// The opener is only called for a valid target, so a broken record can
/// never reach the operating system. The opener receives the normalized
/// target.
pub fn open_validated<E, F>(target: &str, open: F) -> Result<(), LinkError>
where
    F: FnOnce(&str) -> Result<(), E>,
    E: std::fmt::Display,
{
    let normalized = validate_target(target)?;
    open(&normalized).map_err(|error| LinkError::OpenFailed(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_web_links() {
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
    }

    #[test]
    fn rejects_empty_and_malformed_targets() {
        assert_eq!(validate_target(""), Err(LinkError::Empty));
        assert_eq!(validate_target("   "), Err(LinkError::Empty));
        assert_eq!(
            validate_target("example.com"),
            Err(LinkError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("file:///etc/passwd"),
            Err(LinkError::UnsupportedScheme)
        );
        assert_eq!(
            validate_target("javascript:alert(1)"),
            Err(LinkError::UnsupportedScheme)
        );
        assert_eq!(validate_target("https://"), Err(LinkError::MissingHost));
        assert_eq!(
            validate_target("https://bad host.com"),
            Err(LinkError::IllegalCharacter)
        );
        // Surrounding whitespace is trimmed away, but a control character
        // inside the target is refused.
        assert_eq!(
            validate_target("https://example.com\n"),
            Ok("https://example.com".to_string())
        );
        assert_eq!(
            validate_target("https://exam\u{7f}ple.com"),
            Err(LinkError::IllegalCharacter)
        );
    }

    #[test]
    fn rejects_credentials() {
        assert_eq!(
            validate_target("https://user@example.com"),
            Err(LinkError::CredentialsNotAllowed)
        );
        assert_eq!(
            validate_target("https://user:secret@example.com"),
            Err(LinkError::CredentialsNotAllowed)
        );
    }

    #[test]
    fn accepts_hosts_with_valid_ports() {
        assert_eq!(
            validate_target("http://localhost:8080/x").unwrap(),
            "http://localhost:8080/x"
        );
        assert_eq!(
            validate_target("https://example.com:443").unwrap(),
            "https://example.com:443"
        );
    }

    #[test]
    fn rejects_invalid_ports() {
        assert_eq!(
            validate_target("https://example.com:0"),
            Err(LinkError::InvalidPort)
        );
        assert_eq!(
            validate_target("https://example.com:70000"),
            Err(LinkError::InvalidPort)
        );
        assert_eq!(
            validate_target("https://example.com:"),
            Err(LinkError::InvalidPort)
        );
        assert_eq!(
            validate_target("https://example.com:80x"),
            Err(LinkError::InvalidPort)
        );
    }

    #[test]
    fn accepts_ipv6_literals() {
        assert_eq!(
            validate_target("http://[::1]:8080/x").unwrap(),
            "http://[::1]:8080/x"
        );
        assert_eq!(
            validate_target("http://[2001:db8::1]").unwrap(),
            "http://[2001:db8::1]"
        );
        assert_eq!(
            validate_target("http://[not-an-address]"),
            Err(LinkError::InvalidHost)
        );
        assert_eq!(validate_target("http://[::1"), Err(LinkError::InvalidHost));
    }

    #[test]
    fn rejects_invalid_hosts() {
        assert_eq!(
            validate_target("https://exa..mple.com"),
            Err(LinkError::InvalidHost)
        );
        assert_eq!(
            validate_target("https://.example.com"),
            Err(LinkError::InvalidHost)
        );
        assert_eq!(
            validate_target("https://exam ple.com"),
            Err(LinkError::IllegalCharacter)
        );
    }

    #[test]
    fn an_invalid_target_never_reaches_the_opener() {
        let mut opened: Vec<String> = Vec::new();
        let result = open_validated::<&str, _>("https://user:secret@example.com", |target| {
            opened.push(target.to_string());
            Ok(())
        });
        assert!(result.is_err());
        assert!(opened.is_empty(), "the opener must not be called");

        let result = open_validated::<&str, _>("https://example.com", |target| {
            opened.push(target.to_string());
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(opened, vec!["https://example.com".to_string()]);
    }

    #[test]
    fn an_opener_failure_is_reported() {
        let result = open_validated::<&str, _>("https://example.com", |_| Err("boom"));
        assert_eq!(result, Err(LinkError::OpenFailed("boom".to_string())));
    }
}
