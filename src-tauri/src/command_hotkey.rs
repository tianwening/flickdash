use std::collections::HashSet;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use flickdash_core::command_hotkey::{normalize_shortcut, validate_binding, CommandHotkey};
use flickdash_core::model::{CommandPayload, PluginMode};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::hotkey::HotkeyRegistry;

#[allow(dead_code)]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupReport {
    pub registered: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// Registers all enabled command hotkeys at startup. A failure on one binding
/// is recorded and never blocks the launcher hotkey or other bindings.
#[allow(dead_code)]
pub fn apply_startup(
    registry: &mut dyn HotkeyRegistry,
    bindings: &[CommandHotkey],
    launcher_hotkey: &str,
) -> StartupReport {
    let mut report = StartupReport::default();
    let main_norm = normalize_shortcut(launcher_hotkey).ok();
    let mut seen: HashSet<String> = HashSet::new();

    for binding in bindings {
        if !binding.enabled {
            continue;
        }
        let norm = match normalize_shortcut(&binding.shortcut) {
            Ok(norm) => norm,
            Err(err) => {
                report
                    .failed
                    .push((binding.command_id.clone(), err.to_string()));
                continue;
            }
        };
        if main_norm.as_deref() == Some(norm.as_str()) || !seen.insert(norm.clone()) {
            report
                .failed
                .push((binding.command_id.clone(), format!("conflict on {norm}")));
            continue;
        }
        match registry.register(&norm) {
            Ok(()) => report.registered.push(binding.command_id.clone()),
            Err(err) => report.failed.push((binding.command_id.clone(), err)),
        }
    }
    report
}

/// Validates and registers a command hotkey before releasing its previous
/// registration (if any). Returns the normalised shortcut string.
#[allow(dead_code)]
pub fn save_binding(
    registry: &mut dyn HotkeyRegistry,
    command_id: &str,
    requested: &str,
    launcher_hotkey: &str,
    existing: &[CommandHotkey],
) -> Result<String, String> {
    let next = validate_binding(command_id, requested, launcher_hotkey, existing)
        .map_err(|err| err.to_string())?;
    let previous = existing
        .iter()
        .find(|b| b.command_id == command_id && b.enabled)
        .map(|b| b.shortcut.clone());
    if let Some(prev) = &previous {
        if normalize_shortcut(prev).ok().as_deref() == Some(next.as_str()) {
            return Ok(next);
        }
    }
    registry.register(&next)?;
    if let Some(prev) = previous {
        let _ = registry.unregister(&prev);
    }
    Ok(next)
}

/// Unregisters the binding for `command_id` if one is currently active.
#[allow(dead_code)]
pub fn clear_binding(
    registry: &mut dyn HotkeyRegistry,
    command_id: &str,
    existing: &[CommandHotkey],
) {
    if let Some(prev) = existing
        .iter()
        .find(|b| b.command_id == command_id && b.enabled)
    {
        let _ = registry.unregister(&prev.shortcut);
    }
}

/// Unregisters bindings whose `command_id` is no longer present in `valid_ids`
/// and returns the stale command IDs to remove from storage.
#[allow(dead_code)]
pub fn remove_stale(
    registry: &mut dyn HotkeyRegistry,
    valid_ids: &HashSet<String>,
    existing: &[CommandHotkey],
) -> Vec<String> {
    let mut removed = Vec::new();
    for binding in existing {
        if !valid_ids.contains(&binding.command_id) {
            if binding.enabled {
                let _ = registry.unregister(&binding.shortcut);
            }
            removed.push(binding.command_id.clone());
        }
    }
    removed
}

fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn command_hotkeys_list(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<Vec<CommandHotkey>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store poisoned".to_string())?;
    store.list_command_hotkeys().map_err(|err| err.to_string())
}

fn should_show_window_before_activate(app: &AppHandle, command_id: &str) -> bool {
    let state = app.state::<crate::state::AppState>();
    let Ok(index) = state.index.read() else {
        return false;
    };
    let Some(command) = index.find(command_id) else {
        return false;
    };
    match &command.payload {
        CommandPayload::Builtin { action } => {
            flickdash_platform::system::SystemAction::parse(action)
                .is_some_and(|action| action.requires_confirmation())
                || matches!(
                    action.as_str(),
                    "clipboard-history"
                        | "file-search"
                        | "snippets"
                        | "window-layout"
                        | "bookmarks"
                        | "emoji"
                        | "kill-process"
                        | "system-monitor"
                        | "uninstall-app"
                        | "packages"
                        | "create-quicklink"
                        | "search-notes"
                        | "store"
                        | "rescan"
                        | "clear-history"
                )
        }
        CommandPayload::Plugin { mode, .. } => *mode == PluginMode::View,
        CommandPayload::App { .. } | CommandPayload::Link { .. } => false,
    }
}

fn dispatch_command_hotkey(app: &AppHandle, command_id: &str) {
    if crate::builtin_preview() {
        return;
    }
    let show_first = should_show_window_before_activate(app, command_id);
    if show_first && !crate::main_window_visibility_and_focus(app).0 {
        crate::show_window(app);
    }
    let handle = app.clone();
    let id = command_id.to_owned();
    tauri::async_runtime::spawn(async move {
        use tauri::Emitter;
        if let Err(err) = crate::commands::activate(handle.clone(), id, None).await {
            let code = err
                .split(": ")
                .next()
                .filter(|s| s.starts_with("error."))
                .unwrap_or("error.command.unavailable");
            let _ = handle.emit(
                "launcher://notice",
                crate::Notice {
                    code: code.into(),
                    detail: String::new(),
                },
            );
        }
    });
}

fn register_command_hotkey(app: &AppHandle, spec: &str, command_id: String) -> Result<(), String> {
    reserve_command_hotkey(app, spec, command_id, Arc::new(AtomicBool::new(true)))
}

pub(crate) fn reserve_command_hotkey(
    app: &AppHandle,
    spec: &str,
    command_id: String,
    active: Arc<AtomicBool>,
) -> Result<(), String> {
    let (modifiers, code) = crate::hotkey::parse(spec)?;
    let shortcut = Shortcut::new(Some(modifiers), code);
    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed && active.load(Ordering::Acquire) {
                dispatch_command_hotkey(app, &command_id);
            }
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn unregister_command_hotkey(app: &AppHandle, spec: &str) -> Result<(), String> {
    let (modifiers, code) = crate::hotkey::parse(spec)?;
    app.global_shortcut()
        .unregister(Shortcut::new(Some(modifiers), code))
        .map_err(|error| error.to_string())
}

/// Registers all persisted enabled command hotkeys at startup.
/// Individual failures are logged and never block the launcher hotkey.
pub fn install_command_hotkeys(app: &AppHandle) {
    let (launcher_hotkey, bindings) = {
        let state = app.state::<crate::state::AppState>();
        let Ok(store) = state.store.lock() else {
            return;
        };
        let launcher_hotkey = store
            .get_setting("hotkey")
            .ok()
            .flatten()
            .unwrap_or_else(|| crate::DEFAULT_HOTKEY.to_string());
        let bindings = store.list_command_hotkeys().unwrap_or_default();
        (launcher_hotkey, bindings)
    };
    let main_norm = normalize_shortcut(&launcher_hotkey).ok();
    let mut seen: HashSet<String> = HashSet::new();

    for binding in bindings {
        if !binding.enabled {
            continue;
        }
        let Ok(norm) = normalize_shortcut(&binding.shortcut) else {
            continue;
        };
        if main_norm.as_deref() == Some(norm.as_str()) || !seen.insert(norm.clone()) {
            continue;
        }
        if let Err(err) = register_command_hotkey(app, &norm, binding.command_id.clone()) {
            eprintln!(
                "flickdash: failed to register command hotkey {} ({}): {err}",
                binding.command_id, norm
            );
        }
    }
}

#[tauri::command]
pub fn command_hotkey_save(
    app: AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    command_id: String,
    shortcut: String,
) -> Result<CommandHotkey, String> {
    let (normalized, previous) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store poisoned".to_string())?;
        let launcher_hotkey = store
            .get_setting("hotkey")
            .ok()
            .flatten()
            .unwrap_or_else(|| crate::DEFAULT_HOTKEY.to_string());
        let existing = store
            .list_command_hotkeys()
            .map_err(|err| err.to_string())?;
        let normalized = validate_binding(&command_id, &shortcut, &launcher_hotkey, &existing)
            .map_err(|err| err.to_string())?;
        let previous = existing
            .iter()
            .find(|b| b.command_id == command_id && b.enabled)
            .map(|b| b.shortcut.clone());
        (normalized, previous)
    };
    let same_shortcut = previous
        .as_deref()
        .and_then(|prev| normalize_shortcut(prev).ok())
        .as_deref()
        == Some(normalized.as_str());
    let mut registered_new = false;
    if !same_shortcut && !crate::builtin_preview() {
        register_command_hotkey(&app, &normalized, command_id.clone())
            .map_err(|err| format!("error.hotkey.register_failed: {err}"))?;
        registered_new = true;
    }
    let binding = CommandHotkey {
        command_id,
        shortcut: normalized,
        enabled: true,
        updated_at: now_epoch_secs(),
    };
    let persist_result = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store poisoned".to_string())?;
        store
            .upsert_command_hotkey(&binding)
            .map_err(|err| err.to_string())
    };
    if let Err(err) = persist_result {
        if registered_new {
            let _ = unregister_command_hotkey(&app, &binding.shortcut);
        }
        return Err(err);
    }
    if registered_new {
        if let Some(prev) = previous {
            let _ = unregister_command_hotkey(&app, &prev);
        }
    }
    Ok(binding)
}

#[tauri::command]
pub fn command_hotkey_clear(
    app: AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    command_id: String,
) -> Result<(), String> {
    let previous = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store poisoned".to_string())?;
        let existing = store
            .list_command_hotkeys()
            .map_err(|err| err.to_string())?;
        let prev = existing
            .iter()
            .find(|b| b.command_id == command_id && b.enabled)
            .map(|b| b.shortcut.clone());
        store
            .delete_command_hotkey(&command_id)
            .map_err(|err| err.to_string())?;
        prev
    };
    if !crate::builtin_preview() {
        if let Some(prev) = previous {
            let _ = unregister_command_hotkey(&app, &prev);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeRegistry {
        active: HashSet<String>,
        blocked: HashSet<String>,
    }

    impl FakeRegistry {
        fn new(blocked: &[&str]) -> Self {
            Self {
                active: HashSet::new(),
                blocked: blocked.iter().map(|s| s.to_string()).collect(),
            }
        }
    }

    impl HotkeyRegistry for FakeRegistry {
        fn register(&mut self, spec: &str) -> Result<(), String> {
            if self.blocked.contains(spec) {
                return Err("taken by OS".into());
            }
            if !self.active.insert(spec.to_string()) {
                return Err("already registered".into());
            }
            Ok(())
        }

        fn unregister(&mut self, spec: &str) -> Result<(), String> {
            self.active.remove(spec);
            Ok(())
        }
    }

    #[test]
    fn startup_continues_when_one_binding_fails() {
        let mut reg = FakeRegistry::new(&["cmd+shift+x"]);
        let bindings = vec![
            CommandHotkey {
                command_id: "app:bad".into(),
                shortcut: "cmd+shift+x".into(),
                enabled: true,
                updated_at: 1,
            },
            CommandHotkey {
                command_id: "app:good".into(),
                shortcut: "cmd+shift+g".into(),
                enabled: true,
                updated_at: 1,
            },
        ];
        let report = apply_startup(&mut reg, &bindings, "ctrl+alt+space");
        assert_eq!(report.registered, vec!["app:good"]);
        assert_eq!(report.failed.len(), 1);
        assert!(reg.active.contains("cmd+shift+g"));
    }

    #[test]
    fn save_clear_and_remove_stale_behave_safely() {
        let mut reg = FakeRegistry::new(&[]);
        let mut existing = Vec::new();
        let norm = save_binding(
            &mut reg,
            "app:notes",
            "CMD+SHIFT+N",
            "ctrl+alt+space",
            &existing,
        )
        .expect("save");
        assert_eq!(norm, "cmd+shift+n");
        existing.push(CommandHotkey {
            command_id: "app:notes".into(),
            shortcut: norm,
            enabled: true,
            updated_at: 1,
        });

        let valid: HashSet<String> = HashSet::new();
        let stale = remove_stale(&mut reg, &valid, &existing);
        assert_eq!(stale, vec!["app:notes"]);
        assert!(!reg.active.contains("cmd+shift+n"));
    }
}
