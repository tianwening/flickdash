use std::collections::HashSet;

use flickdash_core::command_hotkey::{normalize_shortcut, validate_binding, CommandHotkey};

use crate::hotkey::HotkeyRegistry;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StartupReport {
    pub registered: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// Registers all enabled command hotkeys at startup. A failure on one binding
/// is recorded and never blocks the launcher hotkey or other bindings.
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
                report.failed.push((binding.command_id.clone(), err.to_string()));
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
        let norm = save_binding(&mut reg, "app:notes", "CMD+SHIFT+N", "ctrl+alt+space", &existing)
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
