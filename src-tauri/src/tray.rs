//! The tray menu model and the tray icon itself.
//!
//! The menu is described by plain data so the interesting parts (which
//! actions exist, how they map to command ids) are testable without any
//! window, any menu bar, or the `tray-icon` feature. The icon is only
//! created when `features = ["tray"]` was compiled in *and* the stored
//! setting `tray.enabled` is "true"; both default to off, so a normal build
//! never adds an icon to the menu bar.

use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

/// The setting that turns the tray icon on. Values are "true"/"false" and
/// the default is off.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const TRAY_SETTING: &str = "tray.enabled";

/// The setting that holds the UI language. The tray has no front end of its
/// own, so it reads the same preference the panel uses.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const LOCALE_SETTING: &str = "appearance.locale";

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

/// Titles the front end pushed for the tray menu, keyed by command id.
///
/// The tray is drawn by the operating system and has no front end of its
/// own, so it cannot look a message up in the dictionary itself. The panel
/// pushes the translated titles whenever the language changes; until it
/// does, the built-in Chinese and English labels are used.
static TRAY_TITLES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Stores the tray titles the front end resolved for the current language.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn set_titles(titles: HashMap<String, String>) {
    if let Ok(mut slot) = TRAY_TITLES.lock() {
        *slot = Some(titles);
    }
}

/// The tray titles the front end pushed, if any.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn stored_titles() -> Option<HashMap<String, String>> {
    TRAY_TITLES.lock().ok().and_then(|slot| slot.clone())
}

/// The built-in title of a tray command for the given language.
///
/// `locale` is the language tag in effect; anything that is not Chinese
/// reads as English. These are only the fallback for the case where the
/// front end has not pushed its own titles yet.
fn builtin_title(id: &str, chinese: bool) -> &'static str {
    match (id, chinese) {
        (CMD_SHOW_HIDE, true) => "显示 / 隐藏 Flickdash",
        (CMD_SHOW_HIDE, false) => "Show / Hide Flickdash",
        (CMD_RESCAN, true) => "重新扫描应用",
        (CMD_RESCAN, false) => "Rescan Applications",
        (CMD_SETTINGS, true) => "设置…",
        (CMD_SETTINGS, false) => "Settings…",
        (CMD_QUIT, true) => "退出 Flickdash",
        (CMD_QUIT, false) => "Quit Flickdash",
        _ => "",
    }
}

/// Builds the tray menu model. Pure data: no menu object, no icon, no
/// platform call, so it runs under `cargo test` everywhere.
///
/// `titles` holds the labels the front end resolved from the dictionary,
/// keyed by command id. They win over the built-in fallback, so a language
/// only needs a dictionary entry, not a change in this file.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn menu_model(
    locale: &str,
    titles: Option<&HashMap<String, String>>,
) -> Vec<TrayMenuItem> {
    let chinese = locale.starts_with("zh");
    let title = |id: &str| {
        titles
            .and_then(|map| map.get(id))
            .cloned()
            .unwrap_or_else(|| builtin_title(id, chinese).to_string())
    };
    vec![
        TrayMenuItem {
            id: CMD_SHOW_HIDE.to_string(),
            title: title(CMD_SHOW_HIDE),
            separator: false,
        },
        TrayMenuItem {
            id: CMD_RESCAN.to_string(),
            title: title(CMD_RESCAN),
            separator: false,
        },
        TrayMenuItem {
            id: CMD_SETTINGS.to_string(),
            title: title(CMD_SETTINGS),
            separator: false,
        },
        TrayMenuItem {
            id: String::new(),
            title: String::new(),
            separator: true,
        },
        TrayMenuItem {
            id: CMD_QUIT.to_string(),
            title: title(CMD_QUIT),
            separator: false,
        },
    ]
}

/// The language tag the tray should be drawn in. An explicit preference wins
/// over the system language; "system" and anything unknown follow the system.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn tray_locale(stored: Option<&str>) -> String {
    match stored {
        Some(tag) if !tag.trim().is_empty() && tag != "system" => tag.to_string(),
        _ => flickdash_platform::locale::system_locale(),
    }
}

/// Rebuilds the tray menu in the language that is now in effect.
///
/// Without the `tray` feature there is no menu to rebuild, so this is a
/// no-op in the default build.
pub fn rebuild(app: &tauri::AppHandle) {
    #[cfg(feature = "tray")]
    {
        use tauri::Manager;
        let locale = {
            let state = app.state::<crate::state::AppState>();
            let Ok(store) = state.store.lock() else {
                return;
            };
            store.get_setting(LOCALE_SETTING).ok().flatten()
        };
        let locale = tray_locale(locale.as_deref());
        if let Err(error) = native::install(app, &locale) {
            eprintln!("flickdash: tray rebuild failed: {error}");
        }
    }
    #[cfg(not(feature = "tray"))]
    {
        let _ = app;
    }
}

/// Whether the stored setting enables the tray. Anything but "true" keeps it
/// off, so a missing or corrupt value never shows an unexpected icon.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn tray_enabled(stored: Option<&str>) -> bool {
    matches!(stored, Some("true"))
}

/// Prefix used for menu item ids generated from a plugin `MenuBarExtra`.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub const MENU_BAR_EXTRA_PREFIX: &str = "menubar";

/// One node in a `MenuBarExtra` tree (`Item`, `Submenu`, `Section`, `Separator`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub enum MenuBarExtraNode {
    Item {
        id: String,
        title: String,
        #[serde(default = "default_enabled")]
        enabled: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shortcut: Option<String>,
    },
    Submenu {
        id: String,
        title: String,
        #[serde(default = "default_enabled")]
        enabled: bool,
        #[serde(default)]
        items: Vec<MenuBarExtraNode>,
    },
    Section {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default)]
        items: Vec<MenuBarExtraNode>,
    },
    Separator,
}

#[cfg_attr(not(feature = "tray"), allow(dead_code))]
fn default_enabled() -> bool {
    true
}

/// Top-level descriptor for a `MenuBarExtra` menu bar entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub struct MenuBarExtraDescriptor {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    #[serde(default)]
    pub items: Vec<MenuBarExtraNode>,
}

/// Pure-data tray menu tree produced by mapping a `MenuBarExtraDescriptor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub enum TrayMenuTreeItem {
    Item {
        id: String,
        title: String,
        enabled: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        shortcut: Option<String>,
    },
    Submenu {
        id: String,
        title: String,
        enabled: bool,
        items: Vec<TrayMenuTreeItem>,
    },
    Separator,
}

/// Event payload delivered when a `MenuBarExtra` item is activated.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub struct MenuBarExtraEvent {
    pub extra_id: String,
    pub item_id: String,
}

/// Formats a namespaced menu item id for a `MenuBarExtra` entry.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn menu_bar_item_id(extra_id: &str, item_id: &str) -> String {
    format!("{MENU_BAR_EXTRA_PREFIX}.{extra_id}.{item_id}")
}

/// Parses a namespaced menu item id back into `(extra_id, item_id)`.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn parse_menu_bar_event_id(menu_id: &str) -> Option<(&str, &str)> {
    let rest = menu_id.strip_prefix(MENU_BAR_EXTRA_PREFIX)?.strip_prefix('.')?;
    let (extra_id, item_id) = rest.split_once('.')?;
    if extra_id.is_empty() || item_id.is_empty() {
        return None;
    }
    Some((extra_id, item_id))
}

/// Dispatches a menu event to `handler` if `menu_id` belongs to a `MenuBarExtra`.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn dispatch_menu_bar_event(menu_id: &str, handler: impl FnOnce(MenuBarExtraEvent)) -> bool {
    let Some((extra_id, item_id)) = parse_menu_bar_event_id(menu_id) else {
        return false;
    };
    handler(MenuBarExtraEvent {
        extra_id: extra_id.to_string(),
        item_id: item_id.to_string(),
    });
    true
}

/// Maps a `MenuBarExtraDescriptor` into a normalized `TrayMenuTreeItem` list.
/// Sections are flattened with dividers between non-empty groups, and leading,
/// trailing, or consecutive separators are collapsed.
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub fn map_menu_bar_extra(descriptor: &MenuBarExtraDescriptor) -> Vec<TrayMenuTreeItem> {
    map_nodes(&descriptor.id, &descriptor.items)
}

#[cfg_attr(not(feature = "tray"), allow(dead_code))]
fn push_separator(out: &mut Vec<TrayMenuTreeItem>) {
    if !out.is_empty() && !matches!(out.last(), Some(TrayMenuTreeItem::Separator)) {
        out.push(TrayMenuTreeItem::Separator);
    }
}

#[cfg_attr(not(feature = "tray"), allow(dead_code))]
fn map_nodes(extra_id: &str, nodes: &[MenuBarExtraNode]) -> Vec<TrayMenuTreeItem> {
    let mut out = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        match node {
            MenuBarExtraNode::Item {
                id,
                title,
                enabled,
                shortcut,
            } => {
                out.push(TrayMenuTreeItem::Item {
                    id: menu_bar_item_id(extra_id, id),
                    title: title.clone(),
                    enabled: *enabled,
                    shortcut: shortcut.clone(),
                });
            }
            MenuBarExtraNode::Submenu {
                id,
                title,
                enabled,
                items,
            } => {
                out.push(TrayMenuTreeItem::Submenu {
                    id: menu_bar_item_id(extra_id, id),
                    title: title.clone(),
                    enabled: *enabled,
                    items: map_nodes(extra_id, items),
                });
            }
            MenuBarExtraNode::Section { title, items } => {
                let mapped = map_nodes(extra_id, items);
                let header = title.as_deref().map(str::trim).filter(|t| !t.is_empty());
                if mapped.is_empty() && header.is_none() {
                    continue;
                }
                push_separator(&mut out);
                if let Some(header_title) = header {
                    out.push(TrayMenuTreeItem::Item {
                        id: menu_bar_item_id(extra_id, &format!("section-{index}")),
                        title: header_title.to_string(),
                        enabled: false,
                        shortcut: None,
                    });
                }
                out.extend(mapped);
                push_separator(&mut out);
            }
            MenuBarExtraNode::Separator => {
                push_separator(&mut out);
            }
        }
    }
    while matches!(out.last(), Some(TrayMenuTreeItem::Separator)) {
        out.pop();
    }
    out
}

/// Reads the stored setting and, if the `tray` feature is compiled in and
/// the setting is exactly "true", attaches the tray icon. Without the
/// feature this is a no-op, so the default build can never show one.
pub fn install_if_enabled(app: &tauri::AppHandle) {
    #[cfg(feature = "tray")]
    {
        use tauri::Manager;
        let (stored, locale) = {
            let state = app.state::<crate::state::AppState>();
            let Ok(store) = state.store.lock() else {
                return;
            };
            (
                store.get_setting(TRAY_SETTING).ok().flatten(),
                store.get_setting(LOCALE_SETTING).ok().flatten(),
            )
        };
        if !tray_enabled(stored.as_deref()) {
            return;
        }
        let locale = tray_locale(locale.as_deref());
        if let Err(error) = native::install(app, &locale) {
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
    pub fn install(app: &AppHandle, locale: &str) -> Result<(), String> {
        let titles = super::stored_titles();
        let model = menu_model(locale, titles.as_ref());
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
    fn the_titles_the_front_end_pushed_win_over_the_built_in_labels() {
        let mut titles = HashMap::new();
        titles.insert(CMD_QUIT.to_string(), "やめる".to_string());
        let model = menu_model("ja-JP", Some(&titles));
        let quit = model
            .iter()
            .find(|item| item.id == CMD_QUIT)
            .expect("quit entry");
        assert_eq!(quit.title, "やめる");
    }

    #[test]
    fn the_stored_language_is_used_verbatim() {
        assert_eq!(tray_locale(Some("ja-JP")), "ja-JP");
        assert_eq!(tray_locale(Some("system")), flickdash_platform::locale::system_locale());
    }

    #[test]
    fn the_menu_model_lists_the_four_commands_and_one_separator() {
        let model = menu_model("zh-CN", None);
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
        let first = menu_model("zh-CN", None);
        let second = menu_model("zh-CN", None);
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

    #[test]
    fn menu_bar_extra_maps_items_submenus_sections_and_separators() {
        let descriptor = MenuBarExtraDescriptor {
            id: "clock".to_string(),
            title: Some("Clock".to_string()),
            tooltip: None,
            items: vec![
                MenuBarExtraNode::Separator,
                MenuBarExtraNode::Item {
                    id: "open".to_string(),
                    title: "Open".to_string(),
                    enabled: true,
                    shortcut: Some("Cmd+O".to_string()),
                },
                MenuBarExtraNode::Section {
                    title: Some("Quick".to_string()),
                    items: vec![
                        MenuBarExtraNode::Item {
                            id: "start".to_string(),
                            title: "Start".to_string(),
                            enabled: true,
                            shortcut: None,
                        },
                        MenuBarExtraNode::Separator,
                        MenuBarExtraNode::Separator,
                        MenuBarExtraNode::Submenu {
                            id: "more".to_string(),
                            title: "More".to_string(),
                            enabled: true,
                            items: vec![MenuBarExtraNode::Item {
                                id: "reset".to_string(),
                                title: "Reset".to_string(),
                                enabled: false,
                                shortcut: None,
                            }],
                        },
                    ],
                },
                MenuBarExtraNode::Section {
                    title: None,
                    items: vec![],
                },
                MenuBarExtraNode::Separator,
            ],
        };

        let tree = map_menu_bar_extra(&descriptor);
        assert_eq!(
            tree,
            vec![
                TrayMenuTreeItem::Item {
                    id: "menubar.clock.open".to_string(),
                    title: "Open".to_string(),
                    enabled: true,
                    shortcut: Some("Cmd+O".to_string()),
                },
                TrayMenuTreeItem::Separator,
                TrayMenuTreeItem::Item {
                    id: "menubar.clock.section-2".to_string(),
                    title: "Quick".to_string(),
                    enabled: false,
                    shortcut: None,
                },
                TrayMenuTreeItem::Item {
                    id: "menubar.clock.start".to_string(),
                    title: "Start".to_string(),
                    enabled: true,
                    shortcut: None,
                },
                TrayMenuTreeItem::Separator,
                TrayMenuTreeItem::Submenu {
                    id: "menubar.clock.more".to_string(),
                    title: "More".to_string(),
                    enabled: true,
                    items: vec![TrayMenuTreeItem::Item {
                        id: "menubar.clock.reset".to_string(),
                        title: "Reset".to_string(),
                        enabled: false,
                        shortcut: None,
                    }],
                },
            ]
        );
    }

    #[test]
    fn menu_bar_event_ids_round_trip_and_dispatch() {
        let id = menu_bar_item_id("notes", "item.new");
        assert_eq!(id, "menubar.notes.item.new");
        assert_eq!(parse_menu_bar_event_id(&id), Some(("notes", "item.new")));
        assert_eq!(parse_menu_bar_event_id(CMD_QUIT), None);
        assert_eq!(parse_menu_bar_event_id("menubar.only"), None);
        assert_eq!(parse_menu_bar_event_id("menubar..item"), None);
        assert_eq!(parse_menu_bar_event_id("menubar.notes."), None);

        let mut received = None;
        assert!(dispatch_menu_bar_event(&id, |event| {
            received = Some(event);
        }));
        assert_eq!(
            received,
            Some(MenuBarExtraEvent {
                extra_id: "notes".to_string(),
                item_id: "item.new".to_string(),
            })
        );
        assert!(!dispatch_menu_bar_event(CMD_SHOW_HIDE, |_| {
            panic!("should not dispatch non-menubar command");
        }));
    }
}
