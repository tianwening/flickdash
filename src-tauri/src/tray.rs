//! The tray menu model and the tray icon itself.
//!
//! The menu is described by plain data so the interesting parts (which
//! actions exist, how they map to command ids) are testable without any
//! window, any menu bar, or the `tray-icon` feature. The icon is only
//! created when `features = ["tray"]` was compiled in *and* the stored
//! setting `tray.enabled` is "true"; both default to off, so a normal build
//! never adds an icon to the menu bar.

use serde::Serialize;

/// The setting that turns the tray icon on. Values are "true"/"false" and
/// the default is off.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const TRAY_SETTING: &str = "tray.enabled";

/// Command ids the menu model emits. The click handler maps these back to
/// the same functions the global shortcut and the built-in commands use.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const CMD_SHOW_HIDE: &str = "tray.show-hide";
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const CMD_RESCAN: &str = "tray.rescan";
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const CMD_SETTINGS: &str = "tray.settings";
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const CMD_QUIT: &str = "tray.quit";

/// One entry of the tray menu. `separator` true means the entry is a divider
/// and carries no id or title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub struct TrayMenuItem {
    pub id: String,
    pub title: String,
    pub separator: bool,
}

/// Builds the tray menu model. Pure data: no menu object, no icon, no
/// platform call, so it runs under `cargo test` everywhere.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn menu_model() -> Vec<TrayMenuItem> {
    vec![
        TrayMenuItem {
            id: CMD_SHOW_HIDE.to_string(),
            title: "显示 / 隐藏 Flickdash".to_string(),
            separator: false,
        },
        TrayMenuItem {
            id: CMD_RESCAN.to_string(),
            title: "重新扫描应用".to_string(),
            separator: false,
        },
        TrayMenuItem {
            id: CMD_SETTINGS.to_string(),
            title: "设置…".to_string(),
            separator: false,
        },
        TrayMenuItem {
            id: String::new(),
            title: String::new(),
            separator: true,
        },
        TrayMenuItem {
            id: CMD_QUIT.to_string(),
            title: "退出 Flickdash".to_string(),
            separator: false,
        },
    ]
}

/// Whether the stored setting enables the tray. Anything but "true" keeps it
/// off, so a missing or corrupt value never shows an unexpected icon.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn tray_enabled(stored: Option<&str>) -> bool {
    matches!(stored, Some("true"))
}

/// Reads the stored setting and, if the `tray` feature is compiled in and
/// the setting is exactly "true", attaches the tray icon. Without the
/// feature this is a no-op, so the default build can never show one.
pub fn install_if_enabled(app: &tauri::AppHandle) {
    #[cfg(feature = "tray")]
    {
        use tauri::Manager;
        let stored = {
            let state = app.state::<crate::state::AppState>();
            let Ok(store) = state.store.lock() else {
                return;
            };
            store.get_setting(TRAY_SETTING).ok().flatten()
        };
        if !tray_enabled(stored.as_deref()) {
            return;
        }
        if let Err(error) = native::install(app) {
            eprintln!("flickdash: tray unavailable: {error}");
        }
    }
    #[cfg(not(feature = "tray"))]
    {
        let _ = app;
    }
}

#[cfg(feature = "tray")]
mod native {
    use super::{menu_model, TrayMenuItem, CMD_QUIT, CMD_RESCAN, CMD_SETTINGS, CMD_SHOW_HIDE};
    use tauri::menu::{IsMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    use tauri::{AppHandle, Manager, Wry};

    /// Creates the tray icon with the menu model above. Only compiled with
    /// the `tray` feature; the runtime gate is `super::tray_enabled`.
    pub fn install(app: &AppHandle) -> Result<(), String> {
        let model = menu_model();
        let mut owned: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
        for item in &model {
            match item {
                TrayMenuItem {
                    separator: true, ..
                } => {
                    owned.push(Box::new(
                        PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?,
                    ));
                }
                _ => {
                    owned.push(Box::new(
                        MenuItem::with_id(
                            app,
                            MenuId::from(item.id.as_str()),
                            item.title.clone(),
                            true,
                            None::<String>,
                        )
                        .map_err(|error| error.to_string())?,
                    ));
                }
            }
        }
        let refs: Vec<&dyn IsMenuItem<Wry>> = owned.iter().map(|item| item.as_ref()).collect();
        let menu = Menu::with_items(app, &refs).map_err(|error| error.to_string())?;
        let mut builder = TrayIconBuilder::with_id("flickdash-tray")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(move |app, event| match event.id.as_ref() {
                CMD_SHOW_HIDE => crate::toggle_window(app),
                CMD_RESCAN => {
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        let _ = crate::state::rebuild_index(&handle);
                    });
                }
                CMD_SETTINGS => {
                    crate::show_window(app);
                    let _ = tauri::Emitter::emit(app, "launcher://settings", ());
                }
                CMD_QUIT => {
                    use std::sync::atomic::Ordering;
                    app.state::<crate::state::AppState>()
                        .quitting
                        .store(true, Ordering::Relaxed);
                    app.exit(0);
                }
                _ => {}
            });
        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
        builder.build(app).map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_model_lists_the_four_commands_and_one_separator() {
        let model = menu_model();
        let ids: Vec<&str> = model
            .iter()
            .filter(|i| !i.separator)
            .map(|i| i.id.as_str())
            .collect();
        assert_eq!(ids, vec![CMD_SHOW_HIDE, CMD_RESCAN, CMD_SETTINGS, CMD_QUIT]);
        assert_eq!(model.iter().filter(|i| i.separator).count(), 1);
        for item in model.iter().filter(|i| !i.separator) {
            assert!(!item.title.is_empty());
        }
    }

    #[test]
    fn menu_ids_are_unique_and_stable() {
        let first = menu_model();
        let second = menu_model();
        assert_eq!(first, second, "the model is deterministic");
        let mut ids: Vec<&str> = first
            .iter()
            .filter(|i| !i.separator)
            .map(|i| i.id.as_str())
            .collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count);
    }

    #[test]
    fn the_tray_stays_off_unless_the_setting_says_true() {
        assert!(!tray_enabled(None));
        assert!(!tray_enabled(Some("false")));
        assert!(!tray_enabled(Some("")));
        assert!(!tray_enabled(Some("True")));
        assert!(!tray_enabled(Some(" true")));
        assert!(tray_enabled(Some("true")));
    }
}
