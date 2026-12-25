//! The material of the panel.
//!
//! The launcher has two looks: a frosted glass panel that lets the desktop
//! show through, and a plain solid panel. The material is a setting of its
//! own, independent of the light and dark theme.
//!
//! The glass is a real system material, not a CSS effect:
//!
//! * macOS uses an `NSVisualEffectView` behind the web view.
//! * Windows uses the acrylic effect of the window.
//!
//! When the system cannot provide the material, when the user asked for less
//! transparency or when the effect fails, the panel falls back to the solid
//! look. The fallback is always readable.

use serde::Serialize;
use tauri::window::{Color, Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// The corner radius of the panel. It is also the radius of the system
/// material, so the blur ends where the panel ends.
pub const PANEL_RADIUS: f64 = 20.0;

/// The material of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Material {
    /// The panel is frosted glass.
    Glass,
    /// The panel is a plain, opaque surface.
    Solid,
}

impl Material {
    /// Reads the material from its stored name.
    pub fn from_name(name: &str) -> Material {
        match name.trim().to_ascii_lowercase().as_str() {
            "solid" => Material::Solid,
            _ => Material::Glass,
        }
    }

    /// The stored name of the material.
    pub fn name(self) -> &'static str {
        match self {
            Material::Glass => "glass",
            Material::Solid => "solid",
        }
    }
}

/// What the panel actually looks like.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialStatus {
    /// The material that was asked for.
    pub requested: Material,
    /// The material that is in effect.
    pub effective: Material,
    /// Whether this platform can show a real system material.
    pub supported: bool,
    /// Why the fallback is used.
    pub reason: Option<String>,
}

/// True when the platform can show a real system material.
pub fn supported() -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
}

/// Returns the explicit native window theme override (`Light` / `Dark`), or
/// `None` when the user chose `auto` (follow the OS appearance).
pub fn stored_window_theme(app: &AppHandle) -> Option<tauri::Theme> {
    let state = app.state::<AppState>();
    let theme = state
        .store
        .lock()
        .ok()
        .and_then(|store| {
            store
                .get_setting(crate::state::THEME_SETTING)
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| "auto".to_string());
    match theme.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    }
}

/// Synchronizes every open webview window's native appearance with the stored
/// theme so macOS `NSVisualEffectView` vibrancy matches Light/Dark mode.
pub fn sync_window_themes(app: &AppHandle) {
    let theme = stored_window_theme(app);
    for window in app.webview_windows().values() {
        let _ = window.set_theme(theme);
    }
}

/// Applies the material to a single webview window.
pub fn apply_to_window(
    window: &tauri::WebviewWindow,
    requested: Material,
    solid_color: Option<Color>,
) -> MaterialStatus {
    let _ = window.set_theme(stored_window_theme(window.app_handle()));
    if !supported() {
        set_solid_background(window, solid_color);
        return MaterialStatus {
            requested,
            effective: Material::Solid,
            supported: false,
            reason: Some("this platform has no system material".to_string()),
        };
    }

    let is_settings = window.label() == crate::settings_window::SETTINGS_LABEL;
    let effects = match requested {
        Material::Glass => {
            #[cfg(target_os = "windows")]
            let effect = Effect::Acrylic;
            #[cfg(not(target_os = "windows"))]
            let effect = if is_settings {
                Effect::Sidebar
            } else {
                Effect::Popover
            };
            let mut builder = EffectsBuilder::new()
                .effect(effect)
                .state(if is_settings {
                    EffectState::FollowsWindowActiveState
                } else {
                    EffectState::Active
                });
            if !is_settings {
                builder = builder.radius(PANEL_RADIUS);
            }
            builder.build()
        }
        Material::Solid => EffectsBuilder::new().build(),
    };
    if let Err(error) = window.set_effects(effects) {
        set_solid_background(window, solid_color);
        return MaterialStatus {
            requested,
            effective: Material::Solid,
            supported: true,
            reason: Some(format!("the system material could not be applied: {error}")),
        };
    }
    if requested == Material::Solid && (is_settings || !cfg!(target_os = "macos")) {
        set_solid_background(window, solid_color);
    } else {
        // Keep the launcher window transparent on macOS so the rounded CSS
        // corners are never framed by an opaque square window background.
        let _ = window.set_background_color(None);
    }
    MaterialStatus {
        requested,
        effective: requested,
        supported: true,
        reason: None,
    }
}

/// Applies the material to the panel and, if open, the standalone settings
/// window.
///
/// The window is transparent, so in the solid mode the window background is
/// filled with the given colour. The rounded corners of the panel then show
/// the same colour instead of the desktop.
pub fn apply(app: &AppHandle, requested: Material, solid_color: Option<Color>) -> MaterialStatus {
    let Some(window) = app.get_webview_window("main") else {
        return MaterialStatus {
            requested,
            effective: Material::Solid,
            supported: supported(),
            reason: Some("panel window is missing".to_string()),
        };
    };
    let status = apply_to_window(&window, requested, solid_color);
    if let Some(settings_window) = app.get_webview_window(crate::settings_window::SETTINGS_LABEL) {
        let _ = apply_to_window(&settings_window, requested, solid_color);
    }
    status
}

/// Fills the window with an opaque colour so the rounded corners of a solid
/// panel do not show the desktop.
fn set_solid_background(window: &tauri::WebviewWindow, color: Option<Color>) {
    if let Some(color) = color {
        let _ = window.set_background_color(Some(color));
    }
}

/// The background colour of the panel for the current theme.
///
/// A solid panel fills the window, so the rounded corners show the same
/// colour instead of the desktop.
pub fn panel_background(app: &AppHandle) -> Option<Color> {
    let state = app.state::<AppState>();
    let theme = state
        .store
        .lock()
        .ok()
        .and_then(|store| {
            store
                .get_setting(crate::state::THEME_SETTING)
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| "auto".to_string());
    let dark = match theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => app
            .get_webview_window("main")
            .and_then(|window| window.theme().ok())
            .map(|value| value == tauri::Theme::Dark)
            .unwrap_or(false),
    };
    Some(if dark {
        Color(0x1b, 0x1d, 0x23, 0xff)
    } else {
        Color(0xfb, 0xfb, 0xfd, 0xff)
    })
}

/// Parses a colour of the form `#rrggbb`.
pub fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim().strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    let red = u8::from_str_radix(&value[0..2], 16).ok()?;
    let green = u8::from_str_radix(&value[2..4], 16).ok()?;
    let blue = u8::from_str_radix(&value[4..6], 16).ok()?;
    Some(Color(red, green, blue, 0xff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_names_round_trip() {
        assert_eq!(Material::from_name("glass"), Material::Glass);
        assert_eq!(Material::from_name("SOLID"), Material::Solid);
        assert_eq!(Material::from_name("anything else"), Material::Glass);
        assert_eq!(Material::Glass.name(), "glass");
        assert_eq!(Material::Solid.name(), "solid");
    }

    #[test]
    fn colors_are_parsed() {
        let color = parse_color("#1b1d23").expect("color");
        assert_eq!(color.0, 0x1b);
        assert_eq!(color.1, 0x1d);
        assert_eq!(color.2, 0x23);
        assert_eq!(color.3, 0xff);
        assert!(parse_color("1b1d23").is_none());
        assert!(parse_color("#zzzzzz").is_none());
    }
}
