//! Opt-in for page rendering above 60 frames per second on macOS.
//!
//! WKWebView keeps page updates near 60 per second on purpose. The only
//! switch is a private WebKit preference, the same one the scroll test host
//! (`scripts/scroll-perf/wk-scroll.swift`) flips with `--unlock-120`. This
//! module flips it on live web views, so frames follow the refresh rate of
//! the display the window is on. It defaults to off and is controlled by the
//! `appearance.high_refresh` setting (with `FLICKDASH_HIGH_REFRESH` overriding
//! the stored preference for diagnostics).
//!
//! WebView2 on Windows has no such cap, so nothing is needed there.

use tauri::{AppHandle, Manager};

use crate::state::AppState;

pub const HIGH_REFRESH_SETTING: &str = "appearance.high_refresh";

/// Reads the effective preference: `FLICKDASH_HIGH_REFRESH` overrides the
/// stored setting when present, otherwise `appearance.high_refresh` is used
/// (defaulting to `false`).
pub fn is_enabled(app: &AppHandle) -> bool {
    if let Some(value) = std::env::var_os("FLICKDASH_HIGH_REFRESH") {
        let text = value.to_string_lossy();
        return !text.is_empty() && text != "0" && !text.eq_ignore_ascii_case("false");
    }
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else {
        return false;
    };
    store
        .get_setting(HIGH_REFRESH_SETTING)
        .ok()
        .flatten()
        .is_some_and(|value| value == "true")
}

#[cfg(target_os = "macos")]
mod macos {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel};
    use objc2_foundation::NSString;

    /// The WebKit preference key that keeps page updates near 60 fps.
    const NEAR_60_FPS_PREFERENCE: &str = "PreferPageRenderingUpdatesNear60FPSEnabled";

    pub fn set_enabled_on_window(window: &tauri::WebviewWindow, enabled: bool) {
        let _ = window.with_webview(move |webview| unsafe {
            let web_view: *mut AnyObject = webview.inner().cast();
            if web_view.is_null() {
                return;
            }
            let configuration: Retained<AnyObject> = msg_send![&*web_view, configuration];
            let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
            let Some(preferences_class) = AnyClass::get(c"WKPreferences") else {
                eprintln!("flickdash: high refresh skipped (no WKPreferences class)");
                return;
            };
            let has_features: bool =
                msg_send![preferences_class, respondsToSelector: sel!(_features)];
            let has_setter: bool =
                msg_send![&*preferences, respondsToSelector: sel!(_setEnabled:forFeature:)];
            if !has_features || !has_setter {
                eprintln!("flickdash: high refresh skipped (private selectors unavailable)");
                return;
            }
            let features: Retained<AnyObject> = msg_send![preferences_class, _features];
            let count: usize = msg_send![&*features, count];
            let needle = NSString::from_str(NEAR_60_FPS_PREFERENCE);
            for index in 0..count {
                let feature: Retained<AnyObject> = msg_send![&*features, objectAtIndex: index];
                let key: Retained<AnyObject> = msg_send![&*feature, key];
                let matches: bool = msg_send![&*key, isEqual: &*needle];
                if matches {
                    // Disable the near-60fps cap when high refresh is enabled.
                    let _: () =
                        msg_send![&*preferences, _setEnabled: !enabled, forFeature: &*feature];
                    if std::env::var_os("FLICKDASH_DEBUG").is_some()
                        || std::env::var_os("FLICKDASH_HIGH_REFRESH").is_some()
                    {
                        eprintln!("flickdash: high refresh enabled={enabled} for the web view");
                    }
                    return;
                }
            }
            eprintln!("flickdash: high refresh preference not found");
        });
    }
}

/// Applies the stored preference (or env override) to one web view.
/// Only runs the preference update when enabled so default startup stays untouched.
pub fn apply_stored_to(app: &AppHandle, window: &tauri::WebviewWindow) {
    if is_enabled(app) {
        set_enabled_on_window(window, true);
    }
}

/// Applies the stored preference (or env override) to all currently open web views.
pub fn apply_stored(app: &AppHandle) {
    if !is_enabled(app) {
        return;
    }
    for window in app.webview_windows().values() {
        set_enabled_on_window(window, true);
    }
}

/// Updates all currently open web views immediately after the setting changes.
pub fn apply_all(app: &AppHandle, enabled: bool) {
    for window in app.webview_windows().values() {
        set_enabled_on_window(window, enabled);
    }
}

fn set_enabled_on_window(window: &tauri::WebviewWindow, enabled: bool) {
    #[cfg(target_os = "macos")]
    macos::set_enabled_on_window(window, enabled);
    #[cfg(not(target_os = "macos"))]
    let _ = (window, enabled);
}
