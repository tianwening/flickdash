//! The list of sites the browser feature must not show.
//!
//! A blocked site is written by the user as a domain, for example `bank.com`.
//! The site itself and every page below it are blocked.

/// The host of an address, without the scheme, the user info and the port.
pub fn host_of(url: &str) -> Option<String> {
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest,
        None => url,
    };
    let rest = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let rest = match rest.rsplit_once('@') {
        Some((_, host)) => host,
        None => rest,
    };
    let host = rest.split(':').next().unwrap_or_default();
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// Brings a site the user wrote into the shape the list stores.
///
/// A scheme, a leading `www.`, a path and a trailing dot are removed, so
/// `https://www.Bank.com/login` and `bank.com` describe the same site.
pub fn normalize_site(raw: &str) -> Option<String> {
    let mut value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return None;
    }
    if let Some((_, rest)) = value.split_once("://") {
        value = rest.to_string();
    }
    value = value
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string();
    if let Some((_, rest)) = value.rsplit_once('@') {
        value = rest.to_string();
    }
    value = value.trim_end_matches('.').to_string();
    if let Some(rest) = value.strip_prefix("*.") {
        value = rest.to_string();
    }
    value = value.strip_prefix("www.").unwrap_or(&value).to_string();
    if value.is_empty() || !value.contains('.') {
        return None;
    }
    Some(value)
}

/// Whether an address belongs to one of the blocked sites.
pub fn is_blocked_url(url: &str, blocked: &[String]) -> bool {
    let Some(host) = host_of(url) else {
        return false;
    };
    blocked.iter().any(|site| {
        let Some(site) = normalize_site(site) else {
            return false;
        };
        host == site || host.ends_with(&format!(".{site}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_host_of_an_address() {
        assert_eq!(
            host_of("https://news.example.com/path?a=1"),
            Some("news.example.com".into())
        );
        assert_eq!(
            host_of("http://example.com:8080/x"),
            Some("example.com".into())
        );
        assert_eq!(host_of("example.com"), Some("example.com".into()));
        assert_eq!(host_of(""), None);
    }

    #[test]
    fn normalizes_what_the_user_wrote() {
        assert_eq!(
            normalize_site("  https://WWW.Bank.com/login "),
            Some("bank.com".into())
        );
        assert_eq!(normalize_site("*.bank.com"), Some("bank.com".into()));
        assert_eq!(normalize_site("bank.com."), Some("bank.com".into()));
        assert_eq!(normalize_site("localhost"), None);
        assert_eq!(normalize_site(""), None);
    }

    #[test]
    fn blocks_the_site_and_the_pages_below_it() {
        let blocked = vec!["bank.com".to_string()];
        assert!(is_blocked_url("https://bank.com/login", &blocked));
        assert!(is_blocked_url("https://secure.bank.com/", &blocked));
        assert!(!is_blocked_url("https://notbank.com/", &blocked));
        assert!(!is_blocked_url("https://example.com/", &blocked));
    }

    #[test]
    fn a_broken_entry_blocks_nothing() {
        let blocked = vec!["not a site".to_string()];
        assert!(!is_blocked_url("https://example.com/", &blocked));
    }
}
