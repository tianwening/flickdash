//! The language tag of the running system.
//!
//! The panel localises itself in the front end, so the backend only needs
//! this for the surfaces that have no front end at all: the system tray
//! menu. The tag is a BCP 47 style string such as `zh-CN` or `en-US`.

/// The language tag of the system, normalised to `xx-YY` where possible.
///
/// Unknown or unset systems fall back to `zh-CN`, the base language of the
/// product.
pub fn system_locale() -> String {
    detect().unwrap_or_else(|| "zh-CN".to_string())
}

/// Turns a POSIX locale string such as `zh_CN.UTF-8` into `zh-CN`.
fn from_posix(value: &str) -> Option<String> {
    let base = value.split(['.', '@']).next().unwrap_or("");
    let normalized = base.replace('_', "-");
    let mut parts = normalized.split('-');
    let language = parts.next()?.trim();
    if language.is_empty() {
        return None;
    }
    let language = language.to_ascii_lowercase();
    let region = parts.next().map(|value| value.trim().to_ascii_uppercase());
    match region {
        Some(region) if !region.is_empty() => Some(format!("{language}-{region}")),
        _ => Some(language),
    }
}

#[cfg(target_os = "windows")]
fn detect() -> Option<String> {
    use windows::Win32::Globalization::{
        GetLocaleInfoEx, GetUserDefaultLocaleName, GetUserDefaultUILanguage,
        LOCALE_NAME_SYSTEM_DEFAULT, LOCALE_SNAME,
    };

    // The locale name is the direct answer: `zh-CN`, `en-US` and so on.
    let mut buffer = [0u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(&mut buffer) };
    if length > 0 {
        let name = String::from_utf16_lossy(&buffer[..length as usize]);
        if let Some(tag) = from_posix(&name) {
            return Some(tag);
        }
    }

    // The locale name is not always available, so the language id is the
    // fallback; the short name of the system locale carries the region.
    let language = unsafe { GetUserDefaultUILanguage() };
    if language == 0 {
        return None;
    }
    let name = unsafe {
        let len = GetLocaleInfoEx(
            LOCALE_NAME_SYSTEM_DEFAULT,
            LOCALE_SNAME,
            Some(&mut buffer[..]),
        );
        if len == 0 {
            return None;
        }
        let text = String::from_utf16_lossy(&buffer[..len as usize]);
        text.split(';').next().unwrap_or("").to_string()
    };
    from_posix(&name)
}

#[cfg(target_os = "macos")]
fn detect() -> Option<String> {
    let identifier = objc2_foundation::NSLocale::currentLocale().localeIdentifier();
    from_posix(&identifier.to_string())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn detect() -> Option<String> {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(key) {
            if value.is_empty() || value == "C" || value == "POSIX" {
                continue;
            }
            if let Some(tag) = from_posix(&value) {
                return Some(tag);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::from_posix;

    #[test]
    fn posix_locales_become_language_tags() {
        assert_eq!(from_posix("zh_CN.UTF-8").as_deref(), Some("zh-CN"));
        assert_eq!(from_posix("en_US.UTF-8").as_deref(), Some("en-US"));
        assert_eq!(from_posix("zh-Hant-TW").as_deref(), Some("zh-HANT"));
        assert_eq!(from_posix("C").as_deref(), Some("c"));
    }
}
