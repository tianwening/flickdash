use serde_json::Value;

use crate::open_target;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    ClipboardCopy,
    ClipboardRead,
    /// Reads the clipboard as a whole, not only its text.
    ClipboardReadContents,
    /// Puts text into the application in front.
    ClipboardPaste,
    ClipboardClear,
    OpenTarget,
    ShowToast,
    ShowHud,
    ConfirmAlert,
    CloseWindow,
    PopToRoot,
    StorageGet,
    StorageSet,
    StorageRemove,
    StorageAll,
    Log,
    /// The applications the host knows about.
    GetApplications,
    /// The application that is in front right now.
    GetFrontmostApplication,
    /// Runs another command by name.
    LaunchCommand,
    /// Opens the preferences of the calling extension.
    OpenExtensionPreferences,
    /// Opens the preferences of the running command.
    OpenCommandPreferences,
    /// Starts an OAuth authorization and returns what to send to the server.
    OAuthAuthorizationRequest,
    /// Hands the OAuth callback back to the host.
    OAuthAuthorize,
    /// Reads the stored OAuth tokens of the calling extension.
    OAuthGetTokens,
    /// Stores the OAuth tokens of the calling extension.
    OAuthSetTokens,
    /// Removes the OAuth tokens of the calling extension.
    OAuthRemoveTokens,
    /// Lists tabs from the optional local browser bridge extension.
    BrowserExtensionGetTabs,
    /// Returns the frontmost active tab from the local browser bridge extension.
    BrowserExtensionGetFrontmostTab,
    /// Reads the text the user has selected in the frontmost application.
    GetSelectedText,
    /// Reads the files the user has selected in the file manager.
    GetSelectedFinderItems,
    /// Lists the windows on the active desktop.
    WindowManagementGetWindows,
    /// Returns the window that currently has the focus.
    WindowManagementGetActiveWindow,
    /// Moves or resizes a window.
    WindowManagementSetWindowBounds,
    /// Lists the desktops of the current session.
    WindowManagementGetDesktops,
    /// Performs one HTTPS request after the host authorizes the destination.
    NetworkFetch,
    /// Reads a credential of the calling extension from the system store.
    SecretsGet,
    /// Writes a credential of the calling extension to the system store.
    SecretsSet,
    /// Deletes a credential of the calling extension.
    SecretsDelete,
    /// Lists credential names, never values, of the calling extension.
    SecretsList,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CapabilityError {
    #[error("unknown capability {api}.{method}")]
    Unknown { api: String, method: String },
    #[error("invalid arguments for {api}.{method}: {reason}")]
    InvalidArguments {
        api: String,
        method: String,
        reason: String,
    },
}

const MAX_CLIPBOARD: usize = 1_000_000;
const MAX_KEY: usize = 256;
const MAX_MESSAGE: usize = 4_000;
const MAX_PATH: usize = 4_096;
const MAX_PROVIDER: usize = 256;
const MAX_ENDPOINT: usize = 2_048;
const MAX_CLIENT_ID: usize = 512;
const MAX_SCOPE: usize = 1_024;
const MAX_CODE: usize = 4_096;
const MAX_TOKEN: usize = 16 * 1024;
const MAX_WINDOW_ID: u64 = u32::MAX as u64;
const MAX_WINDOW_COORDINATE: i64 = 100_000;
const MAX_WINDOW_EXTENT: u64 = 100_000;
const MAX_NETWORK_BODY: usize = 1024 * 1024;
const MAX_HEADER_NAME: usize = 128;
const MAX_HEADER_VALUE: usize = 8_192;
const MAX_HEADERS: usize = 64;
const MAX_NETWORK_TIMEOUT_MS: i64 = 30_000;

pub fn resolve(api: &str, method: &str) -> Result<Capability, CapabilityError> {
    let capability = match (api, method) {
        ("Clipboard", "copy") => Capability::ClipboardCopy,
        ("Clipboard", "readText") => Capability::ClipboardRead,
        ("Clipboard", "read") => Capability::ClipboardReadContents,
        ("Clipboard", "paste") => Capability::ClipboardPaste,
        ("Clipboard", "clear") => Capability::ClipboardClear,
        ("System", "open") => Capability::OpenTarget,
        ("System", "showToast") => Capability::ShowToast,
        ("System", "showHud") => Capability::ShowHud,
        ("System", "confirmAlert") => Capability::ConfirmAlert,
        ("System", "closeMainWindow") => Capability::CloseWindow,
        ("System", "popToRoot") => Capability::PopToRoot,
        ("Storage", "getItem") => Capability::StorageGet,
        ("Storage", "setItem") => Capability::StorageSet,
        ("Storage", "removeItem") => Capability::StorageRemove,
        ("Storage", "allItems") => Capability::StorageAll,
        ("Log", "log") => Capability::Log,
        ("System", "getApplications") => Capability::GetApplications,
        ("System", "getFrontmostApplication") => Capability::GetFrontmostApplication,
        ("System", "launchCommand") => Capability::LaunchCommand,
        ("System", "openExtensionPreferences") => Capability::OpenExtensionPreferences,
        ("System", "openCommandPreferences") => Capability::OpenCommandPreferences,
        ("OAuth", "authorizationRequest") => Capability::OAuthAuthorizationRequest,
        ("OAuth", "authorize") => Capability::OAuthAuthorize,
        ("OAuth", "getTokens") => Capability::OAuthGetTokens,
        ("OAuth", "setTokens") => Capability::OAuthSetTokens,
        ("OAuth", "removeTokens") => Capability::OAuthRemoveTokens,
        ("BrowserExtension", "getTabs") => Capability::BrowserExtensionGetTabs,
        ("BrowserExtension", "getFrontmostTab") => Capability::BrowserExtensionGetFrontmostTab,
        ("System", "getSelectedText") => Capability::GetSelectedText,
        ("System", "getSelectedFinderItems") => Capability::GetSelectedFinderItems,
        ("WindowManagement", "getWindowsOnActiveDesktop") => Capability::WindowManagementGetWindows,
        ("WindowManagement", "getActiveWindow") => Capability::WindowManagementGetActiveWindow,
        ("WindowManagement", "setWindowBounds") => Capability::WindowManagementSetWindowBounds,
        ("WindowManagement", "getDesktops") => Capability::WindowManagementGetDesktops,
        ("Network", "fetch") => Capability::NetworkFetch,
        ("Secrets", "get") => Capability::SecretsGet,
        ("Secrets", "set") => Capability::SecretsSet,
        ("Secrets", "delete") => Capability::SecretsDelete,
        ("Secrets", "list") => Capability::SecretsList,
        _ => {
            return Err(CapabilityError::Unknown {
                api: api.to_string(),
                method: method.to_string(),
            })
        }
    };
    Ok(capability)
}

fn invalid(capability: Capability, reason: &str) -> CapabilityError {
    let (api, method) = match capability {
        Capability::ClipboardCopy => ("Clipboard", "copy"),
        Capability::ClipboardRead => ("Clipboard", "readText"),
        Capability::ClipboardReadContents => ("Clipboard", "read"),
        Capability::ClipboardPaste => ("Clipboard", "paste"),
        Capability::ClipboardClear => ("Clipboard", "clear"),
        Capability::OpenTarget => ("System", "open"),
        Capability::ShowToast => ("System", "showToast"),
        Capability::ShowHud => ("System", "showHud"),
        Capability::ConfirmAlert => ("System", "confirmAlert"),
        Capability::CloseWindow => ("System", "closeMainWindow"),
        Capability::PopToRoot => ("System", "popToRoot"),
        Capability::StorageGet => ("Storage", "getItem"),
        Capability::StorageSet => ("Storage", "setItem"),
        Capability::StorageRemove => ("Storage", "removeItem"),
        Capability::StorageAll => ("Storage", "allItems"),
        Capability::Log => ("Log", "log"),
        Capability::GetApplications => ("System", "getApplications"),
        Capability::GetFrontmostApplication => ("System", "getFrontmostApplication"),
        Capability::LaunchCommand => ("System", "launchCommand"),
        Capability::OpenExtensionPreferences => ("System", "openExtensionPreferences"),
        Capability::OpenCommandPreferences => ("System", "openCommandPreferences"),
        Capability::OAuthAuthorizationRequest => ("OAuth", "authorizationRequest"),
        Capability::OAuthAuthorize => ("OAuth", "authorize"),
        Capability::OAuthGetTokens => ("OAuth", "getTokens"),
        Capability::OAuthSetTokens => ("OAuth", "setTokens"),
        Capability::OAuthRemoveTokens => ("OAuth", "removeTokens"),
        Capability::BrowserExtensionGetTabs => ("BrowserExtension", "getTabs"),
        Capability::BrowserExtensionGetFrontmostTab => ("BrowserExtension", "getFrontmostTab"),
        Capability::GetSelectedText => ("System", "getSelectedText"),
        Capability::GetSelectedFinderItems => ("System", "getSelectedFinderItems"),
        Capability::WindowManagementGetWindows => ("WindowManagement", "getWindowsOnActiveDesktop"),
        Capability::WindowManagementGetActiveWindow => ("WindowManagement", "getActiveWindow"),
        Capability::WindowManagementSetWindowBounds => ("WindowManagement", "setWindowBounds"),
        Capability::WindowManagementGetDesktops => ("WindowManagement", "getDesktops"),
        Capability::NetworkFetch => ("Network", "fetch"),
        Capability::SecretsGet => ("Secrets", "get"),
        Capability::SecretsSet => ("Secrets", "set"),
        Capability::SecretsDelete => ("Secrets", "delete"),
        Capability::SecretsList => ("Secrets", "list"),
    };
    CapabilityError::InvalidArguments {
        api: api.to_string(),
        method: method.to_string(),
        reason: reason.to_string(),
    }
}

fn object_arg(
    capability: Capability,
    args: &[Value],
) -> Result<&serde_json::Map<String, Value>, CapabilityError> {
    args.first()
        .and_then(|value| value.as_object())
        .ok_or_else(|| invalid(capability, "expected an object argument"))
}

fn string_field(
    capability: Capability,
    map: &serde_json::Map<String, Value>,
    key: &str,
    max: usize,
    required: bool,
) -> Result<Option<String>, CapabilityError> {
    match map.get(key) {
        None | Some(Value::Null) => {
            if required {
                Err(invalid(capability, &format!("missing {key}")))
            } else {
                Ok(None)
            }
        }
        Some(Value::String(text)) => {
            if text.len() > max {
                Err(invalid(capability, &format!("{key} is too long")))
            } else if text
                .chars()
                .any(|value| value.is_control() && value != '\n')
            {
                Err(invalid(
                    capability,
                    &format!("{key} has control characters"),
                ))
            } else {
                Ok(Some(text.clone()))
            }
        }
        Some(_) => Err(invalid(capability, &format!("{key} must be a string"))),
    }
}

fn validate_key(
    capability: Capability,
    map: &serde_json::Map<String, Value>,
) -> Result<String, CapabilityError> {
    let key = string_field(capability, map, "key", MAX_KEY, true)?
        .ok_or_else(|| invalid(capability, "missing key"))?;
    if key.is_empty() {
        return Err(invalid(capability, "key must not be empty"));
    }
    Ok(key)
}

/// Reads an integer field and rejects values outside the given range.
fn integer_field(
    capability: Capability,
    map: &serde_json::Map<String, Value>,
    key: &str,
    min: i64,
    max: i64,
    required: bool,
) -> Result<Option<i64>, CapabilityError> {
    match map.get(key) {
        None | Some(Value::Null) => {
            if required {
                Err(invalid(capability, &format!("missing {key}")))
            } else {
                Ok(None)
            }
        }
        Some(value) => {
            let number = value
                .as_i64()
                .ok_or_else(|| invalid(capability, &format!("{key} must be an integer")))?;
            if number < min || number > max {
                Err(invalid(capability, &format!("{key} is out of range")))
            } else {
                Ok(Some(number))
            }
        }
    }
}

/// Only web and mail links are accepted. The rules live in
/// [`crate::open_target`] so the same value is checked here and again right
/// before it is handed to the operating system.
fn validate_target(capability: Capability, target: &str) -> Result<(), CapabilityError> {
    match open_target::validate_target(target) {
        Ok(_) => Ok(()),
        Err(error) => Err(invalid(capability, &error.to_string())),
    }
}

pub fn validate_args(capability: Capability, args: &[Value]) -> Result<(), CapabilityError> {
    match capability {
        Capability::ClipboardRead
        | Capability::ClipboardClear
        | Capability::CloseWindow
        | Capability::PopToRoot
        | Capability::StorageAll => Ok(()),
        Capability::ClipboardCopy => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "text", MAX_CLIPBOARD, true)?;
            Ok(())
        }
        Capability::OpenTarget => {
            let map = object_arg(capability, args)?;
            let target = string_field(capability, map, "target", MAX_MESSAGE, true)?
                .ok_or_else(|| invalid(capability, "missing target"))?;
            validate_target(capability, &target)
        }
        Capability::ShowToast => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "title", MAX_MESSAGE, true)?;
            string_field(capability, map, "message", MAX_MESSAGE, false)?;
            string_field(capability, map, "style", 32, false)?;
            Ok(())
        }
        Capability::ShowHud => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "title", MAX_MESSAGE, true)?;
            Ok(())
        }
        Capability::ConfirmAlert => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "title", MAX_MESSAGE, true)?;
            string_field(capability, map, "message", MAX_MESSAGE, false)?;
            string_field(capability, map, "primaryTitle", 128, false)?;
            string_field(capability, map, "primaryStyle", 32, false)?;
            string_field(capability, map, "dismissTitle", 128, false)?;
            Ok(())
        }
        Capability::StorageGet | Capability::StorageRemove => {
            let map = object_arg(capability, args)?;
            validate_key(capability, map)?;
            Ok(())
        }
        Capability::StorageSet => {
            let map = object_arg(capability, args)?;
            validate_key(capability, map)?;
            string_field(capability, map, "value", MAX_CLIPBOARD, true)?;
            Ok(())
        }
        Capability::Log => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "level", 16, false)?;
            string_field(capability, map, "message", MAX_MESSAGE, true)?;
            Ok(())
        }
        Capability::GetApplications => {
            if args.is_empty() {
                return Ok(());
            }
            let map = object_arg(capability, args)?;
            string_field(capability, map, "path", MAX_PATH, false)?;
            Ok(())
        }
        Capability::GetFrontmostApplication
        | Capability::OpenExtensionPreferences
        | Capability::OpenCommandPreferences
        | Capability::OAuthGetTokens
        | Capability::OAuthRemoveTokens
        | Capability::BrowserExtensionGetTabs
        | Capability::BrowserExtensionGetFrontmostTab
        | Capability::GetSelectedText
        | Capability::GetSelectedFinderItems
        | Capability::WindowManagementGetWindows
        | Capability::WindowManagementGetActiveWindow
        | Capability::WindowManagementGetDesktops
        | Capability::SecretsList => Ok(()),
        Capability::NetworkFetch => {
            let map = object_arg(capability, args)?;
            let url = string_field(capability, map, "url", MAX_ENDPOINT, true)?
                .ok_or_else(|| invalid(capability, "missing url"))?;
            if !url.starts_with("https://") {
                return Err(invalid(capability, "only https URLs are allowed"));
            }
            let method = string_field(capability, map, "method", 16, false)?
                .unwrap_or_else(|| "GET".to_string())
                .to_ascii_uppercase();
            if !matches!(
                method.as_str(),
                "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD"
            ) {
                return Err(invalid(capability, "unsupported HTTP method"));
            }
            if let Some(headers) = map.get("headers") {
                let headers = headers
                    .as_object()
                    .ok_or_else(|| invalid(capability, "headers must be an object"))?;
                if headers.len() > MAX_HEADERS {
                    return Err(invalid(capability, "too many headers"));
                }
                for (name, value) in headers {
                    let value = value
                        .as_str()
                        .ok_or_else(|| invalid(capability, "header values must be strings"))?;
                    if name.is_empty()
                        || name.len() > MAX_HEADER_NAME
                        || name.chars().any(|ch| {
                            !(ch.is_ascii_alphanumeric()
                                || matches!(
                                    ch,
                                    '!' | '#'
                                        | '$'
                                        | '%'
                                        | '&'
                                        | '\''
                                        | '*'
                                        | '+'
                                        | '-'
                                        | '.'
                                        | '^'
                                        | '_'
                                        | '`'
                                        | '|'
                                        | '~'
                                ))
                        })
                    {
                        return Err(invalid(capability, "invalid header name"));
                    }
                    if value.len() > MAX_HEADER_VALUE
                        || value
                            .chars()
                            .any(|ch| ch == '\r' || ch == '\n' || ch.is_control())
                    {
                        return Err(invalid(capability, "invalid header value"));
                    }
                }
            }
            if let Some(body) = map.get("body") {
                let body = body
                    .as_str()
                    .ok_or_else(|| invalid(capability, "body must be a string"))?;
                if body.len() > MAX_NETWORK_BODY {
                    return Err(invalid(capability, "body is too large"));
                }
            }
            if let Some(timeout) = map.get("timeoutMs") {
                let value = timeout
                    .as_i64()
                    .ok_or_else(|| invalid(capability, "timeoutMs must be an integer"))?;
                if !(100..=MAX_NETWORK_TIMEOUT_MS).contains(&value) {
                    return Err(invalid(capability, "timeoutMs is out of range"));
                }
            }
            Ok(())
        }
        Capability::SecretsGet | Capability::SecretsDelete => {
            let map = object_arg(capability, args)?;
            validate_secret_key(capability, map)?;
            Ok(())
        }
        Capability::SecretsSet => {
            let map = object_arg(capability, args)?;
            validate_secret_key(capability, map)?;
            string_field(capability, map, "value", MAX_TOKEN, true)?;
            Ok(())
        }
        Capability::WindowManagementSetWindowBounds => {
            let map = object_arg(capability, args)?;
            let window_id =
                integer_field(capability, map, "windowId", 1, MAX_WINDOW_ID as i64, true)?
                    .ok_or_else(|| invalid(capability, "missing windowId"))?;
            if window_id == 0 {
                return Err(invalid(capability, "windowId must not be zero"));
            }
            let bounds = map
                .get("bounds")
                .and_then(|value| value.as_object())
                .ok_or_else(|| invalid(capability, "missing bounds"))?;
            integer_field(
                capability,
                bounds,
                "x",
                -MAX_WINDOW_COORDINATE,
                MAX_WINDOW_COORDINATE,
                true,
            )?;
            integer_field(
                capability,
                bounds,
                "y",
                -MAX_WINDOW_COORDINATE,
                MAX_WINDOW_COORDINATE,
                true,
            )?;
            let width = integer_field(
                capability,
                bounds,
                "width",
                1,
                MAX_WINDOW_EXTENT as i64,
                true,
            )?
            .ok_or_else(|| invalid(capability, "missing width"))?;
            let height = integer_field(
                capability,
                bounds,
                "height",
                1,
                MAX_WINDOW_EXTENT as i64,
                true,
            )?
            .ok_or_else(|| invalid(capability, "missing height"))?;
            if width == 0 || height == 0 {
                return Err(invalid(capability, "bounds must have a positive size"));
            }
            Ok(())
        }
        Capability::LaunchCommand => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "name", MAX_MESSAGE, false)?;
            string_field(capability, map, "commandId", MAX_MESSAGE, false)?;
            string_field(capability, map, "extensionId", MAX_PROVIDER, false)?;
            Ok(())
        }
        Capability::OAuthAuthorizationRequest => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "providerId", MAX_PROVIDER, true)?;
            string_field(capability, map, "providerName", MAX_PROVIDER, false)?;
            string_field(capability, map, "endpoint", MAX_ENDPOINT, false)?;
            string_field(capability, map, "clientId", MAX_CLIENT_ID, false)?;
            string_field(capability, map, "scope", MAX_SCOPE, false)?;
            Ok(())
        }
        Capability::OAuthAuthorize => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "state", MAX_MESSAGE, true)?;
            string_field(capability, map, "code", MAX_CODE, false)?;
            string_field(capability, map, "error", MAX_MESSAGE, false)?;
            Ok(())
        }
        Capability::OAuthSetTokens => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "providerId", MAX_PROVIDER, true)?;
            let tokens = map
                .get("tokens")
                .and_then(|value| value.as_object())
                .ok_or_else(|| invalid(capability, "missing tokens"))?;
            string_field(capability, tokens, "accessToken", MAX_TOKEN, true)?;
            string_field(capability, tokens, "refreshToken", MAX_TOKEN, false)?;
            string_field(capability, tokens, "scope", MAX_SCOPE, false)?;
            Ok(())
        }
        Capability::ClipboardReadContents => Ok(()),
        Capability::ClipboardPaste => {
            let map = object_arg(capability, args)?;
            string_field(capability, map, "text", MAX_CLIPBOARD, false)?;
            Ok(())
        }
    }
}

fn validate_secret_key(
    capability: Capability,
    map: &serde_json::Map<String, Value>,
) -> Result<String, CapabilityError> {
    let key = string_field(capability, map, "key", MAX_KEY, true)?
        .ok_or_else(|| invalid(capability, "missing key"))?;
    let valid = !key.is_empty()
        && !key.starts_with('.')
        && key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ':'));
    if !valid {
        return Err(invalid(capability, "invalid secret key"));
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn resolves_known_capabilities() {
        assert_eq!(
            resolve("Clipboard", "copy").expect("capability"),
            Capability::ClipboardCopy
        );
        assert_eq!(
            resolve("Storage", "allItems").expect("capability"),
            Capability::StorageAll
        );
    }

    #[test]
    fn rejects_unknown_capabilities() {
        assert!(matches!(
            resolve("System", "exec"),
            Err(CapabilityError::Unknown { .. })
        ));
        assert!(matches!(
            resolve("ChildProcess", "spawn"),
            Err(CapabilityError::Unknown { .. })
        ));
    }

    #[test]
    fn validates_clipboard_arguments() {
        assert!(validate_args(Capability::ClipboardCopy, &[json!({"text": "hello"})]).is_ok());
        assert!(validate_args(Capability::ClipboardCopy, &[json!({"text": 5})]).is_err());
        assert!(validate_args(Capability::ClipboardCopy, &[]).is_err());
        assert!(validate_args(Capability::ClipboardRead, &[]).is_ok());
    }

    #[test]
    fn validates_open_targets() {
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "https://example.com"})]
        )
        .is_ok());
        assert!(
            validate_args(Capability::OpenTarget, &[json!({"target": "mailto:a@b.c"})]).is_ok()
        );
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "/Applications/Safari.app"})]
        )
        .is_err());
        assert!(validate_args(Capability::OpenTarget, &[json!({"target": "whoami"})]).is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "file:///etc/passwd"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "javascript:alert(1)"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "ftp://example.com"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "C:\\Program Files\\App\\app.exe"})]
        )
        .is_err());
        assert!(validate_args(Capability::OpenTarget, &[json!({"target": ""})]).is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "https://exam\u{7f}ple.com"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OpenTarget,
            &[json!({"target": "https://example.com/".to_string() + &"a".repeat(2100)})]
        )
        .is_err());
    }

    #[test]
    fn validates_storage_arguments() {
        assert!(validate_args(
            Capability::StorageSet,
            &[json!({"key": "token", "value": "abc"})]
        )
        .is_ok());
        assert!(validate_args(
            Capability::StorageSet,
            &[json!({"key": "", "value": "abc"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::StorageGet,
            &[json!({"key": "x".repeat(MAX_KEY + 1)})]
        )
        .is_err());
    }

    #[test]
    fn rejects_control_characters_in_messages() {
        assert!(validate_args(
            Capability::ShowToast,
            &[json!({"title": "bad\u{0007}title"})]
        )
        .is_err());
    }

    #[test]
    fn resolves_the_host_query_capabilities() {
        assert_eq!(
            resolve("System", "getApplications").expect("capability"),
            Capability::GetApplications
        );
        assert_eq!(
            resolve("System", "getFrontmostApplication").expect("capability"),
            Capability::GetFrontmostApplication
        );
        assert_eq!(
            resolve("System", "launchCommand").expect("capability"),
            Capability::LaunchCommand
        );
        assert_eq!(
            resolve("System", "openExtensionPreferences").expect("capability"),
            Capability::OpenExtensionPreferences
        );
        assert_eq!(
            resolve("System", "openCommandPreferences").expect("capability"),
            Capability::OpenCommandPreferences
        );
        assert_eq!(
            resolve("OAuth", "authorizationRequest").expect("capability"),
            Capability::OAuthAuthorizationRequest
        );
        assert_eq!(
            resolve("OAuth", "getTokens").expect("capability"),
            Capability::OAuthGetTokens
        );
        assert_eq!(
            resolve("OAuth", "setTokens").expect("capability"),
            Capability::OAuthSetTokens
        );
        assert_eq!(
            resolve("OAuth", "removeTokens").expect("capability"),
            Capability::OAuthRemoveTokens
        );
        assert!(matches!(
            resolve("OAuth", "refreshAccessToken"),
            Err(CapabilityError::Unknown { .. })
        ));
    }

    #[test]
    fn validates_the_arguments_of_the_new_capabilities() {
        assert!(validate_args(Capability::GetApplications, &[]).is_ok());
        assert!(validate_args(
            Capability::GetApplications,
            &[json!({"path": "/Applications"})]
        )
        .is_ok());
        assert!(validate_args(Capability::GetApplications, &[json!({"path": 5})]).is_err());
        assert!(validate_args(Capability::GetFrontmostApplication, &[]).is_ok());
        assert!(validate_args(Capability::LaunchCommand, &[json!({"name": "Safari"})]).is_ok());
        assert!(validate_args(
            Capability::LaunchCommand,
            &[json!({"commandId": "app:com.apple.Safari"})]
        )
        .is_ok());
        assert!(validate_args(Capability::LaunchCommand, &[]).is_err());
        assert!(validate_args(
            Capability::OAuthAuthorizationRequest,
            &[json!({"providerId": "example"})]
        )
        .is_ok());
        assert!(validate_args(
            Capability::OAuthAuthorizationRequest,
            &[json!({"providerName": "example"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OAuthAuthorize,
            &[json!({"state": "abc", "code": "xyz"})]
        )
        .is_ok());
        assert!(validate_args(Capability::OAuthAuthorize, &[json!({"code": "xyz"})]).is_err());
        assert!(validate_args(
            Capability::OAuthSetTokens,
            &[json!({"providerId": "example", "tokens": {"accessToken": "abc"}})]
        )
        .is_ok());
        assert!(validate_args(
            Capability::OAuthSetTokens,
            &[json!({"providerId": "example", "tokens": {}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::OAuthSetTokens,
            &[json!({"providerId": "example"})]
        )
        .is_err());
    }

    #[test]
    fn resolves_selection_and_window_management_capabilities() {
        assert_eq!(
            resolve("System", "getSelectedText").expect("capability"),
            Capability::GetSelectedText
        );
        assert_eq!(
            resolve("System", "getSelectedFinderItems").expect("capability"),
            Capability::GetSelectedFinderItems
        );
        assert_eq!(
            resolve("WindowManagement", "getWindowsOnActiveDesktop").expect("capability"),
            Capability::WindowManagementGetWindows
        );
        assert_eq!(
            resolve("WindowManagement", "getActiveWindow").expect("capability"),
            Capability::WindowManagementGetActiveWindow
        );
        assert_eq!(
            resolve("WindowManagement", "setWindowBounds").expect("capability"),
            Capability::WindowManagementSetWindowBounds
        );
        assert_eq!(
            resolve("WindowManagement", "getDesktops").expect("capability"),
            Capability::WindowManagementGetDesktops
        );
    }

    #[test]
    fn validates_selection_capability_arguments() {
        assert!(validate_args(Capability::GetSelectedText, &[]).is_ok());
        assert!(validate_args(Capability::GetSelectedFinderItems, &[]).is_ok());
        assert!(validate_args(Capability::GetSelectedText, &[json!({"unexpected": true})]).is_ok());
    }

    #[test]
    fn validates_window_bounds_arguments() {
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 12, "bounds": {"x": 0, "y": 0, "width": 800, "height": 600}})]
        )
        .is_ok());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"bounds": {"x": 0, "y": 0, "width": 800, "height": 600}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 0, "bounds": {"x": 0, "y": 0, "width": 800, "height": 600}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 12, "bounds": {"x": 0, "y": 0, "width": 0, "height": 600}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 12, "bounds": {"x": 0, "y": 0, "width": 800}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 12, "bounds": {"x": "0", "y": 0, "width": 800, "height": 600}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::WindowManagementSetWindowBounds,
            &[json!({"windowId": 12, "bounds": {"x": 0, "y": 0, "width": 800, "height": 999_999}})]
        )
        .is_err());
    }

    #[test]
    fn resolves_network_and_secrets_capabilities() {
        assert_eq!(
            resolve("Network", "fetch").unwrap(),
            Capability::NetworkFetch
        );
        assert_eq!(resolve("Secrets", "get").unwrap(), Capability::SecretsGet);
        assert_eq!(resolve("Secrets", "set").unwrap(), Capability::SecretsSet);
        assert_eq!(
            resolve("Secrets", "delete").unwrap(),
            Capability::SecretsDelete
        );
        assert_eq!(resolve("Secrets", "list").unwrap(), Capability::SecretsList);
    }

    #[test]
    fn network_arguments_require_https_and_bounded_headers() {
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({
                "url": "https://api.example.com/items",
                "method": "GET",
                "headers": {"accept": "application/json"},
                "timeoutMs": 5000
            })]
        )
        .is_ok());
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({"url": "http://127.0.0.1/items"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com", "method": "TRACE"})]
        )
        .is_err());
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com", "headers": {"x-test": "a\r\nb"}})]
        )
        .is_err());
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com", "body": "x".repeat(MAX_NETWORK_BODY + 1)})]
        )
        .is_err());
        assert!(validate_args(
            Capability::NetworkFetch,
            &[json!({"url": "https://api.example.com", "timeoutMs": 10})]
        )
        .is_err());
    }

    #[test]
    fn secret_arguments_use_safe_names_and_bounded_values() {
        assert!(validate_args(
            Capability::SecretsSet,
            &[json!({"key": "github.token", "value": "synthetic"})]
        )
        .is_ok());
        assert!(validate_args(Capability::SecretsGet, &[json!({"key": ".hidden"})]).is_err());
        assert!(validate_args(
            Capability::SecretsSet,
            &[json!({"key": "token", "value": "x".repeat(MAX_TOKEN + 1)})]
        )
        .is_err());
    }
}
