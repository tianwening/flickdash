//! Only inspect named migration fields. Never walk arbitrary plugin preferences.
use super::*;
use crate::command_hotkey::{normalize_shortcut, validate_binding, CommandHotkey};
use serde_json::{Map, Value};
use std::collections::HashSet;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Bindings {
    pub hotkeys: Vec<(String, String)>,
    pub favorites: Vec<String>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CurrentBindings {
    pub launcher: String,
    pub hotkeys: Vec<CommandHotkey>,
    pub favorites: Vec<String>,
    pub windows: bool,
}

fn command(row: &Map<String, Value>) -> Option<String> {
    first_string(
        row,
        &[
            "commandId",
            "command",
            "commandName",
            "bundleIdentifier",
            "id",
            "name",
        ],
    )
}

fn shortcut(value: &Value) -> Option<String> {
    if let Some(spec) = value.as_str() {
        return Some(spec.to_owned());
    }
    let row = value.as_object()?;
    if let Some(spec) = row.get("shortcut").or_else(|| row.get("hotkey")) {
        return shortcut(spec);
    }
    let mut parts: Vec<_> = row
        .get("modifiers")?
        .as_array()?
        .iter()
        .map(Value::as_str)
        .collect::<Option<_>>()?;
    parts.push(row.get("key")?.as_str()?);
    Some(parts.join("+"))
}

fn read_rows(rows: &Value, parsed: &mut ParsedExport, commands: bool) {
    let mut add = |id: String, row: &Value| {
        if commands {
            if let Some(alias) = row.get("alias").and_then(Value::as_str) {
                parsed.aliases.push(RawAlias {
                    alias: alias.into(),
                    command: id.clone(),
                });
            }
            if ["favorite", "isFavorite", "pinned", "isPinned"]
                .iter()
                .any(|k| row[*k] == true)
            {
                parsed.bindings.favorites.push(id.clone());
            }
            if row.get("hotkey").is_none() && row.get("shortcut").is_none() {
                return;
            }
        }
        parsed
            .bindings
            .hotkeys
            .push((id, shortcut(row).unwrap_or_default()));
    };
    if let Some(list) = rows.as_array() {
        for row in list {
            if let Some(id) = row.as_object().and_then(command) {
                add(id, row);
            }
        }
    } else if let Some(map) = rows.as_object() {
        for (id, row) in map {
            add(id.clone(), row);
        }
    }
}

pub(super) fn read(root: &Map<String, Value>, parsed: &mut ParsedExport) -> bool {
    let mut found = false;
    for map in std::iter::once(root).chain(root.get("settings").and_then(Value::as_object)) {
        for key in ["hotkeys", "hotKeys", "commandHotkeys", "commands"] {
            if let Some(rows) = map.get(key) {
                found = true;
                read_rows(rows, parsed, key == "commands");
            }
        }
        for key in [
            "favorites",
            "favourites",
            "pinnedCommands",
            "favoriteCommands",
        ] {
            if let Some(rows) = map.get(key).and_then(Value::as_array) {
                found = true;
                parsed
                    .bindings
                    .favorites
                    .extend(rows.iter().filter_map(|row| {
                        row.as_str()
                            .map(str::to_owned)
                            .or_else(|| command(row.as_object()?))
                    }));
            }
        }
    }
    if let Some(aliases) = root.get("settings").and_then(|v| v.get("aliases")) {
        found = true;
        if let Some(table) = aliases.as_object() {
            parsed
                .aliases
                .extend(read_alias_map(table).unwrap_or_default());
        } else if let Some(rows) = aliases.as_array() {
            parsed
                .aliases
                .extend(rows.iter().filter_map(|row| read_alias(row.as_object()?)));
        }
    }
    for key in ["extensions", "installedExtensions", "nodeExtensions"] {
        if let Some(rows) = root.get(key).and_then(Value::as_array) {
            found = true;
            for row in rows {
                let name = row
                    .as_str()
                    .map(str::to_owned)
                    .or_else(|| first_string(row.as_object()?, &["name", "id", "title"]));
                if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
                    parsed
                        .bindings
                        .extensions
                        .push(truncate_chars(&name, MAX_KEY_CHARS));
                }
            }
        }
    }
    found
}

fn normalize(spec: &str, windows: bool) -> Option<String> {
    let spec = spec
        .replace('⌘', "cmd+")
        .replace('⌥', "alt+")
        .replace('⇧', "shift+")
        .replace('⌃', "ctrl+")
        .replace('␣', "space");
    let normalized = normalize_shortcut(&spec).ok()?;
    if windows && normalized.starts_with("cmd+") {
        if normalized.starts_with("cmd+ctrl+") {
            return None;
        }
        return Some(normalized.replacen("cmd+", "ctrl+", 1));
    }
    Some(normalized)
}

// Bindings require a unique identity or exact title, never fuzzy keywords.
pub(super) fn exact<'a>(source: &str, data: &'a ExistingData) -> Option<&'a CommandCandidate> {
    let name = source.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(item) = data.commands.iter().find(|c| c.id == name) {
        return Some(item);
    }
    // Source names are import identifiers, not localized Flickdash titles.
    let mapped = match name.to_ascii_lowercase().as_str() {
        "clipboard history" | "com.raycast.core-features.clipboard-history" => {
            "builtin:clipboard-history"
        }
        "search files" | "file search" => "builtin:file-search",
        "search snippets" | "snippets" => "builtin:snippets",
        "search emoji & symbols" => "builtin:emoji",
        "search bookmarks" => "builtin:bookmarks",
        "search notes" => "builtin:search-notes",
        _ => "",
    };
    let mut hits = data.commands.iter().filter(|c| {
        c.id == mapped
            || c.title.eq_ignore_ascii_case(name)
            || ["app:", "builtin:"]
                .iter()
                .any(|prefix| c.id.strip_prefix(prefix) == Some(name))
    });
    let hit = hits.next()?;
    hits.next().is_none().then_some(hit)
}

pub(super) fn classify(raw: &Bindings, data: &ExistingData, out: &mut Vec<Candidate>) {
    let mut favorites: HashSet<_> = data.bindings.favorites.iter().map(String::as_str).collect();
    for name in &raw.favorites {
        let mut row = pending(ImportCategory::Favorites, name);
        if let Some(hit) = exact(name, data) {
            row.reason = None;
            if favorites.insert(&hit.id) {
                row.status = ItemStatus::New;
                row.operation = Some(ImportOperation::SaveFavorite {
                    command_id: hit.id.clone(),
                });
            } else {
                row.status = ItemStatus::Duplicate;
            }
        }
        out.push(row);
    }
    let mut bindings = data.bindings.hotkeys.clone();
    for (name, spec) in &raw.hotkeys {
        let mut row = pending(ImportCategory::Hotkeys, name);
        let Some(key) = normalize(spec, data.bindings.windows) else {
            row.status = ItemStatus::Unsupported;
            row.reason = Some("import.binding.invalid".into());
            out.push(row);
            continue;
        };
        row.key = format!("{key} → {}", row.key);
        if let Some(hit) = exact(name, data) {
            let previous = bindings.iter().find(|b| b.command_id == hit.id);
            if previous.is_some_and(|b| normalize_shortcut(&b.shortcut).ok().as_ref() == Some(&key))
            {
                row.status = ItemStatus::Duplicate;
                row.reason = None;
            } else if previous.is_some()
                || validate_binding(&hit.id, &key, &data.bindings.launcher, &bindings).is_err()
                || bindings.iter().any(|b| {
                    !b.enabled && normalize_shortcut(&b.shortcut).ok().as_ref() == Some(&key)
                })
            {
                row.status = ItemStatus::Conflict;
                row.reason = Some("import.binding.conflict".into());
            } else {
                row.status = ItemStatus::New;
                row.reason = None;
                bindings.push(CommandHotkey {
                    command_id: hit.id.clone(),
                    shortcut: key.clone(),
                    enabled: true,
                    updated_at: 0,
                });
                row.operation = Some(ImportOperation::SaveHotkey {
                    command_id: hit.id.clone(),
                    shortcut: key,
                });
            }
        }
        out.push(row);
    }
}

fn pending(category: ImportCategory, name: &str) -> Candidate {
    reported(
        category,
        truncate_chars(name, MAX_KEY_CHARS),
        ItemStatus::Pending,
        "import.binding.unmatched",
        vec![],
        vec![],
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> ExistingData {
        let mut data = ExistingData::new();
        data.bindings.launcher = "cmd+space".into();
        for (id, title) in [
            ("app:org.test.a", "Alpha"),
            ("app:b", "Beta"),
            ("app:c", "Same"),
            ("app:d", "Same"),
            (
                "builtin:clipboard-history",
                "builtin.clipboard-history.title",
            ),
        ] {
            data.commands.push(CommandCandidate {
                id: id.into(),
                title: title.into(),
                keywords: vec!["keyword".into()],
                aliases: vec![],
            });
        }
        data
    }

    #[test]
    fn named_records_skip_ambiguous_unavailable_and_conflicting_targets() {
        let source = r#"{"settings":{"commands":[
          {"commandId":"org.test.a","hotkey":{"key":"k","modifiers":["command","shift"]},"alias":"al","isFavorite":true},
          {"command":"Beta","hotkey":"⌘⇧K"},
          {"command":"Beta","hotkey":"⌘Space"},
          {"command":"Same","hotkey":"ctrl+a"},
          {"command":"keyword","hotkey":"ctrl+b"},
          {"command":"Beta","hotkey":"⌘⌘"},
          {"command":"Alpha","hotkey":"alt+f1"}
        ]},"pinnedCommands":["app:b","Beta","Missing"],"extensions":[{"name":"tool","preferences":{"token":"excluded"}}]}"#;
        let data = data();
        let a = analyze("test.json", source.as_bytes(), &data, 1).unwrap();
        let summary = a.preview.summary(ImportCategory::Hotkeys);
        assert_eq!(
            (
                summary.total,
                summary.conflicts,
                summary.pending,
                summary.unsupported
            ),
            (7, 3, 2, 1)
        );
        assert_eq!(a.preview.summary(ImportCategory::Favorites).duplicates, 1);
        assert!(a.preview.pending_aliases.is_empty());
        assert_eq!(a.preview.extensions, ["tool"]);
        assert!(!serde_json::to_string(&a.preview)
            .unwrap()
            .contains("excluded"));
        for policy in [
            ConflictPolicy::Skip,
            ConflictPolicy::Rename,
            ConflictPolicy::Overwrite,
        ] {
            let plan = build_plan(&a, &data, &[ImportCategory::Hotkeys], policy, 1);
            assert_eq!(plan.len(), 1);
            assert_eq!(plan.skipped.len(), a.candidates.len() - 1);
            assert!(
                matches!(&plan.operations[0].operation, ImportOperation::SaveHotkey {command_id,shortcut} if command_id=="app:org.test.a" && shortcut=="cmd+shift+k")
            );
        }
    }

    #[test]
    fn windows_maps_command_to_control_and_preserves_local_bindings() {
        let mut data = data();
        data.bindings.windows = true;
        data.bindings.hotkeys.push(CommandHotkey {
            command_id: "app:b".into(),
            shortcut: "ctrl+b".into(),
            enabled: false,
            updated_at: 1,
        });
        let source = r#"{"hotkeys":{"Clipboard History":"⌘⇧C","Alpha":"⌘B","Beta":"ctrl+g"},"favorites":["app:b","Alpha"]}"#;
        let a = analyze("test.json", source.as_bytes(), &data, 1).unwrap();
        assert_eq!(a.preview.summary(ImportCategory::Hotkeys).conflicts, 2);
        let plan = build_plan(&a, &data, &ImportCategory::all(), ConflictPolicy::Skip, 1);
        assert_eq!(plan.len(), 3);
        assert!(
            matches!(&plan.operations[2].operation, ImportOperation::SaveHotkey {command_id,shortcut} if command_id=="builtin:clipboard-history" && shortcut=="ctrl+shift+c")
        );
        assert_eq!(normalize("ctrl+cmd+a", true), None);
    }

    #[test]
    fn review_only_extensions_never_create_operations() {
        let a = analyze("test.json", br#"{"installedExtensions":[{"name":"demo","commands":[{"name":"Alpha","hotkey":"cmd+c"}]}]}"#, &data(), 1).unwrap();
        assert!(a.candidates.is_empty());
        assert_eq!(a.preview.extension_count, 1);
    }

    #[test]
    fn named_query_is_usable_after_import() {
        let a = analyze("test.json", br#"[{"name":"Search","url":"https://example.org?q={argument name=\"Search words\"}"}]"#, &data(), 1).unwrap();
        assert_eq!(a.candidates[0].status, ItemStatus::New);
        assert!(
            matches!(&a.candidates[0].operation, Some(ImportOperation::SaveLink { target, .. }) if target == "https://example.org?q={argument}")
        );
    }
}
