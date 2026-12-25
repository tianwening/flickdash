use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const SETTINGS_LABEL: &str = "settings";
pub const SETTINGS_DEFAULT_WIDTH: f64 = 780.0;
pub const SETTINGS_DEFAULT_HEIGHT: f64 = 580.0;
pub const SETTINGS_MIN_WIDTH: f64 = 700.0;
pub const SETTINGS_MIN_HEIGHT: f64 = 500.0;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsNavigatePayload {
    pub section: Option<String>,
    pub extension_id: Option<String>,
}

fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b':' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}

fn initial_settings_url(section: Option<&str>, extension_id: Option<&str>) -> String {
    let mut url = String::from("index.html?window=settings");
    if let Some(section) = section.filter(|value| !value.trim().is_empty()) {
        url.push_str("&section=");
        url.push_str(&encode_query_value(section.trim()));
    }
    if let Some(extension_id) = extension_id.filter(|value| !value.trim().is_empty()) {
        url.push_str("&extension=");
        url.push_str(&encode_query_value(extension_id.trim()));
    }
    url
}

/// Opens or focuses the standalone Settings window and navigates to the
/// requested section or extension detail page.
pub fn open(
    app: &AppHandle,
    section: Option<String>,
    extension_id: Option<String>,
) -> Result<(), String> {
    // Dismiss the launcher panel without restoring focus to the previous app,
    // because the Settings window is about to take focus.
    crate::hide_window(app, false, true);

    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        #[cfg(target_os = "macos")]
        let _ = flickdash_platform::activate_self();
        if section.is_some() || extension_id.is_some() {
            let payload = SettingsNavigatePayload {
                section,
                extension_id,
            };
            let _ = window.emit("settings://navigate", payload);
        }
        return Ok(());
    }

    let url = initial_settings_url(section.as_deref(), extension_id.as_deref());
    let mut builder = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(url.into()))
        .title("Flickdash")
        .inner_size(SETTINGS_DEFAULT_WIDTH, SETTINGS_DEFAULT_HEIGHT)
        .min_inner_size(SETTINGS_MIN_WIDTH, SETTINGS_MIN_HEIGHT)
        .resizable(true)
        .decorations(true)
        .center()
        .visible(true)
        .transparent(cfg!(any(target_os = "macos", target_os = "windows")));

    #[cfg(target_os = "macos")]
    {
        builder = builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true);
    }

    let window = builder
        .build()
        .map_err(|error| format!("error.settings.open_failed: {error}"))?;

    let requested = crate::commands::stored_material_value(app);
    let color = crate::material::panel_background(app);
    let _ = crate::material::apply_to_window(&window, requested, color);

    let _ = window.show();
    let _ = window.set_focus();
    #[cfg(target_os = "macos")]
    let _ = flickdash_platform::activate_self();
    Ok(())
}

/// Closes the standalone Settings window if it is currently open.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.close();
    }
}
