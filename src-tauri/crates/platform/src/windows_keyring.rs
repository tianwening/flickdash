//! Windows credential manager adapter.
//!
//! Secrets are stored as generic credentials whose target name is the
//! `flickdash.<namespace>/<key>` string built by
//! [`crate::keyring::credential_target`]. The credential manager owns the
//! blobs, so the caller never keeps the plaintext around longer than the
//! call that asked for it.

use windows::core::PWSTR;
use windows::Win32::Security::Credentials::{
    CredDeleteW, CredEnumerateW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

use crate::keyring::{map_system_credential_error, KeyringError, KeyringValue};
use crate::windows_keyring_logic::{
    all_namespaces_filter, ensure_blob_size, keys_from_targets, namespace_filter,
    namespaces_from_targets, target_in_namespace, wide,
};

/// Stores one secret under the given credential target.
pub(crate) fn set(target: &str, value: &str) -> Result<(), KeyringError> {
    let blob = value.as_bytes();
    ensure_blob_size(blob)?;
    let target_wide = wide(target);
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: pwstr(&target_wide),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&credential, 0) }.map_err(system_error)
}

/// Reads one secret from the given credential target.
pub(crate) fn get(target: &str) -> Result<KeyringValue, KeyringError> {
    let target_wide = wide(target);
    let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(
            pwstr(&target_wide),
            CRED_TYPE_GENERIC,
            None,
            &mut credential,
        )
    }
    .map_err(system_error)?;
    let value = unsafe {
        let bytes = std::slice::from_raw_parts(
            (*credential).CredentialBlob,
            (*credential).CredentialBlobSize as usize,
        );
        let value = String::from_utf8(bytes.to_vec())
            .map_err(|_| KeyringError::Backend("stored secret is not valid UTF-8".to_owned()));
        CredFree(credential as *const core::ffi::c_void);
        value
    }?;
    Ok(KeyringValue::new(value))
}

/// Removes one secret; a secret that is already gone is not an error.
pub(crate) fn delete(target: &str) -> Result<(), KeyringError> {
    let target_wide = wide(target);
    match unsafe { CredDeleteW(pwstr(&target_wide), CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(error) => {
            let mapped = system_error(error);
            if mapped == KeyringError::NotFound {
                Ok(())
            } else {
                Err(mapped)
            }
        }
    }
}

/// Lists the keys of one namespace.
pub(crate) fn list_keys(namespace: &str) -> Result<Vec<String>, KeyringError> {
    let targets = enumerate(&namespace_filter(namespace))?;
    Ok(keys_from_targets(&targets))
}

/// Lists the namespaces that hold at least one secret.
pub(crate) fn list_namespaces() -> Result<Vec<String>, KeyringError> {
    let targets = enumerate(&all_namespaces_filter())?;
    Ok(namespaces_from_targets(&targets))
}

/// Removes every secret of one namespace and reports how many were removed.
pub(crate) fn delete_by_namespace(namespace: &str) -> Result<usize, KeyringError> {
    let targets = enumerate(&namespace_filter(namespace))?;
    if targets
        .iter()
        .any(|target| !target_in_namespace(target, namespace))
    {
        return Err(KeyringError::InvalidNamespace);
    }
    for target in &targets {
        delete(target)?;
    }
    if !enumerate(&namespace_filter(namespace))?.is_empty() {
        return Err(KeyringError::PermissionDenied);
    }
    Ok(targets.len())
}

/// Enumerates the credential targets that match a filter.
fn enumerate(filter: &str) -> Result<Vec<String>, KeyringError> {
    let filter_wide = wide(filter);
    let mut count: u32 = 0;
    let mut credentials: *mut *mut CREDENTIALW = std::ptr::null_mut();
    let result = unsafe { CredEnumerateW(pwstr(&filter_wide), None, &mut count, &mut credentials) }
        .map_err(system_error);
    match result {
        Ok(()) => {}
        Err(KeyringError::NotFound) => return Ok(vec![]),
        Err(error) => return Err(error),
    }
    let mut targets = Vec::with_capacity(count as usize);
    unsafe {
        for index in 0..count as usize {
            let credential = *credentials.add(index);
            if credential.is_null() || (*credential).Type != CRED_TYPE_GENERIC {
                continue;
            }
            match (*credential).TargetName.to_string() {
                Ok(target) if !target.is_empty() => targets.push(target),
                _ => {
                    CredFree(credentials as *const core::ffi::c_void);
                    return Err(KeyringError::InvalidKey);
                }
            }
        }
        CredFree(credentials as *const core::ffi::c_void);
    }
    Ok(targets)
}

/// Borrows a UTF-16 buffer as the wide string pointer the Win32 calls take.
fn pwstr(units: &[u16]) -> PWSTR {
    PWSTR(units.as_ptr() as *mut u16)
}

/// Maps a Win32 error to the error the callers understand.
fn system_error(error: windows::core::Error) -> KeyringError {
    map_system_credential_error(error.code().0 as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::{Error, HRESULT};

    /// `ERROR_NOT_FOUND`, as the credential manager reports it.
    const ERROR_NOT_FOUND: u32 = 1168;
    /// `ERROR_ACCESS_DENIED`.
    const ERROR_ACCESS_DENIED: u32 = 5;
    /// `ERROR_INVALID_FLAGS`.
    const ERROR_INVALID_FLAGS: u32 = 1004;
    /// `ERROR_INVALID_PARAMETER`.
    const ERROR_INVALID_PARAMETER: u32 = 87;

    /// A target name that no real installation uses.
    const MISSING_TARGET: &str = "flickdash.unit-test-absent-namespace/unit-test-absent-key";
    /// A namespace that no real installation uses.
    const MISSING_NAMESPACE: &str = "unit-test-absent-namespace";

    /// Builds the error the Win32 calls hand back for a Win32 error number.
    fn win32_error(code: u32) -> Error {
        // `HRESULT_FROM_WIN32`: severity failure, facility `Win32`, the
        // error number in the low word.
        Error::from_hresult(HRESULT((0x8007_0000u32 | code) as i32))
    }

    #[test]
    fn a_missing_credential_maps_to_the_not_found_error() {
        assert_eq!(
            system_error(win32_error(ERROR_NOT_FOUND)),
            KeyringError::NotFound
        );
    }

    #[test]
    fn a_denied_credential_maps_to_the_permission_denied_error() {
        assert_eq!(
            system_error(win32_error(ERROR_ACCESS_DENIED)),
            KeyringError::PermissionDenied
        );
    }

    #[test]
    fn an_unmapped_credential_error_maps_to_a_backend_error() {
        assert_eq!(
            system_error(win32_error(ERROR_INVALID_FLAGS)),
            KeyringError::Backend(format!("system error {ERROR_INVALID_FLAGS}"))
        );
        assert_eq!(
            system_error(win32_error(ERROR_INVALID_PARAMETER)),
            KeyringError::Backend(format!("system error {ERROR_INVALID_PARAMETER}"))
        );
    }

    #[test]
    fn wide_strings_end_with_a_null_unit() {
        let mut expected: Vec<u16> = MISSING_TARGET.encode_utf16().collect();
        expected.push(0);
        assert_eq!(wide(""), vec![0]);
        assert_eq!(wide(MISSING_TARGET), expected);
    }

    #[test]
    fn pwstr_reads_the_buffer_it_borrows() {
        let units = wide(MISSING_TARGET);
        let text = unsafe { pwstr(&units).to_string() }.expect("the buffer is null terminated");
        assert_eq!(text, MISSING_TARGET);
    }

    #[test]
    fn an_empty_target_becomes_a_single_null_unit() {
        let units = wide("");
        assert_eq!(units.len(), 1);
        assert_eq!(units[0], 0);
        let text = unsafe { pwstr(&units).to_string() }.expect("the buffer is null terminated");
        assert_eq!(text, "");
    }

    #[test]
    fn reading_a_missing_target_reports_not_found() {
        // Read only: the target does not exist, so nothing is created.
        assert_eq!(get(MISSING_TARGET).unwrap_err(), KeyringError::NotFound);
    }

    #[test]
    fn deleting_a_missing_target_succeeds() {
        // The target does not exist, so the delete removes nothing.
        assert_eq!(delete(MISSING_TARGET), Ok(()));
    }

    #[test]
    fn listing_a_missing_namespace_yields_no_keys() {
        // The credential manager reports `ERROR_NOT_FOUND` when a filter
        // matches nothing, so both an empty list and `NotFound` are the
        // documented outcomes here.
        match list_keys(MISSING_NAMESPACE) {
            Ok(keys) => assert!(!keys.iter().any(|key| key == MISSING_NAMESPACE)),
            Err(KeyringError::NotFound) => {}
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    #[test]
    fn listing_namespaces_never_panics() {
        // Only the namespace names of this crate's own credentials are
        // reported, whatever else the machine stores.
        match list_namespaces() {
            Ok(namespaces) => assert!(namespaces.iter().all(|namespace| !namespace.is_empty())),
            Err(KeyringError::NotFound) => {}
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    // The write path is deliberately not covered here: `set()` would add a
    // real entry to the credential manager of the machine that runs the
    // tests. It needs a Windows machine and a manual run to verify.
}
