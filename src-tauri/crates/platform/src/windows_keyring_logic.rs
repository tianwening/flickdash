//! Platform independent parts of the Windows credential manager adapter.
//!
//! The Win32 calls live in [`crate::windows_keyring`], which only exists on
//! Windows. The filters and the target bookkeeping live here, so they are
//! covered by the same tests on every platform.

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use crate::keyring::{
    parse_credential_target, KeyringError, MAX_SYSTEM_CREDENTIAL_BYTES, SERVICE_PREFIX,
};

/// The credential enumeration filter that selects one namespace.
pub(crate) fn namespace_filter(namespace: &str) -> String {
    format!("{SERVICE_PREFIX}{namespace}/*")
}

/// The credential enumeration filter that selects every namespace.
pub(crate) fn all_namespaces_filter() -> String {
    format!("{SERVICE_PREFIX}*")
}

/// The keys of the given targets, sorted and without duplicates.
///
/// Targets that this crate did not write are ignored.
pub(crate) fn keys_from_targets(targets: &[String]) -> Vec<String> {
    let mut keys: Vec<String> = targets
        .iter()
        .filter_map(|target| parse_credential_target(target).map(|(_, key)| key))
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// The namespaces of the given targets, sorted and without duplicates.
///
/// Targets that this crate did not write are ignored.
pub(crate) fn namespaces_from_targets(targets: &[String]) -> Vec<String> {
    let mut namespaces: Vec<String> = targets
        .iter()
        .filter_map(|target| parse_credential_target(target).map(|(namespace, _)| namespace))
        .collect();
    namespaces.sort();
    namespaces.dedup();
    namespaces
}

/// Tells whether one credential target belongs to the given namespace.
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(crate) fn target_in_namespace(target: &str, namespace: &str) -> bool {
    parse_credential_target(target)
        .map(|(found, _)| found == namespace)
        .unwrap_or(false)
}

/// Rejects a secret blob that the credential manager would not accept.
pub(crate) fn ensure_blob_size(blob: &[u8]) -> Result<(), KeyringError> {
    if blob.len() > MAX_SYSTEM_CREDENTIAL_BYTES {
        return Err(KeyringError::TooLarge {
            size: blob.len(),
            limit: MAX_SYSTEM_CREDENTIAL_BYTES,
        });
    }
    Ok(())
}

/// Encodes a string as the null terminated UTF-16 the Win32 calls expect.
pub(crate) fn wide(value: &str) -> Vec<u16> {
    let mut units: Vec<u16> = value.encode_utf16().collect();
    units.push(0);
    units
}

#[cfg(test)]
mod tests {
    use super::*;

    fn targets(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn namespace_filter_selects_only_that_namespace() {
        assert_eq!(namespace_filter("ext-a"), "flickdash.ext-a/*");
    }

    #[test]
    fn all_namespaces_filter_selects_every_namespace() {
        assert_eq!(all_namespaces_filter(), "flickdash.*");
    }

    #[test]
    fn keys_are_extracted_sorted_and_deduplicated() {
        let names = targets(&[
            "flickdash.ext-a/token",
            "flickdash.ext-a/api_key",
            "flickdash.ext-a/token",
            "flickdash.ext-b/token",
            "other-app/token",
            "flickdash.ext-a",
            "flickdash./token",
            "flickdash.ext-a/",
        ]);
        assert_eq!(
            keys_from_targets(&names),
            vec!["api_key".to_owned(), "token".to_owned()]
        );
    }

    #[test]
    fn namespaces_are_extracted_sorted_and_deduplicated() {
        let names = targets(&[
            "flickdash.ext-b/token",
            "flickdash.ext-a/token",
            "flickdash.ext-b/api_key",
            "other-app/token",
            "flickdash.ext-a",
            "flickdash./token",
        ]);
        assert_eq!(
            namespaces_from_targets(&names),
            vec!["ext-a".to_owned(), "ext-b".to_owned()]
        );
    }

    #[test]
    fn empty_target_lists_yield_empty_results() {
        assert!(keys_from_targets(&[]).is_empty());
        assert!(namespaces_from_targets(&[]).is_empty());
    }

    #[test]
    fn namespace_membership_is_decided_by_the_target_name() {
        assert!(target_in_namespace("flickdash.ext-a/token", "ext-a"));
        assert!(!target_in_namespace("flickdash.ext-b/token", "ext-a"));
        assert!(!target_in_namespace("other-app/token", "ext-a"));
        assert!(!target_in_namespace("flickdash.ext-a", "ext-a"));
        assert!(!target_in_namespace("flickdash.ext-a/", "ext-a"));
    }

    #[test]
    fn oversized_blobs_are_rejected() {
        let blob = vec![0u8; MAX_SYSTEM_CREDENTIAL_BYTES + 1];
        assert_eq!(
            ensure_blob_size(&blob).unwrap_err(),
            KeyringError::TooLarge {
                size: MAX_SYSTEM_CREDENTIAL_BYTES + 1,
                limit: MAX_SYSTEM_CREDENTIAL_BYTES,
            }
        );
    }

    #[test]
    fn blob_at_the_limit_is_accepted() {
        let blob = vec![0u8; MAX_SYSTEM_CREDENTIAL_BYTES];
        assert_eq!(ensure_blob_size(&blob), Ok(()));
    }

    #[test]
    fn wide_strings_end_with_a_null_unit() {
        assert_eq!(wide(""), vec![0]);
        assert_eq!(wide("ab"), vec![b'a' as u16, b'b' as u16, 0]);
    }

    #[test]
    fn wide_strings_keep_non_ascii_code_units() {
        assert_eq!(wide("é"), vec![0xE9, 0]);
        // A character outside the basic multilingual plane becomes a
        // surrogate pair.
        assert_eq!(wide("😀"), vec![0xD83D, 0xDE00, 0]);
    }
}
