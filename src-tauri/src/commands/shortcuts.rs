use super::*;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AliasView {
    pub command_id: String,
    pub alias: String,
    pub title: String,
    /// True when the target command is gone (for example the app was
    /// uninstalled). The alias is kept so the user can delete it.
    pub missing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkView {
    pub id: String,
    pub title: String,
    pub target: String,
    /// False when the stored target does not pass the link rules. Such a
    /// record is kept so it can be corrected, but it is not in the index
    /// and it cannot be opened.
    pub valid: bool,
    /// Why the target was refused, in the language of the interface.
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryView {
    pub query: String,
    pub use_count: u32,
    pub last_used: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetView {
    pub command_id: String,
    pub title: String,
}

pub(super) fn title_for(state: &AppState, command_id: &str) -> String {
    state
        .index
        .read()
        .ok()
        .and_then(|index| index.find(command_id).map(|command| command.title.clone()))
        .unwrap_or_else(|| command_id.to_string())
}

pub(super) fn command_exists(state: &AppState, command_id: &str) -> bool {
    state
        .index
        .read()
        .map(|index| index.find(command_id).is_some())
        .unwrap_or(false)
}

/// Resolves a user supplied target to a command id. Exact title matches win
/// over keyword matches, and both win over a fuzzy match.
pub(super) fn resolve_target(state: &AppState, target: &str) -> Result<String, String> {
    let needle = target.to_lowercase();
    let index = state
        .index
        .read()
        .map_err(|_| "index is poisoned".to_string())?;

    if let Some(command) = index
        .commands()
        .iter()
        .find(|command| command.title.to_lowercase() == needle)
    {
        return Ok(command.id.clone());
    }
    if let Some(command) = index.commands().iter().find(|command| {
        command
            .keywords
            .iter()
            .chain(command.aliases.iter())
            .any(|value| value.to_lowercase() == needle)
    }) {
        return Ok(command.id.clone());
    }

    let usage = state
        .usage
        .read()
        .map_err(|_| "usage is poisoned".to_string())?;
    let results = index.search(
        target,
        flickdash_core::fuzzy::Sensitivity::Medium,
        &usage,
        now_seconds(),
        5,
    );
    results
        .first()
        .map(|item| item.command.id.clone())
        .ok_or_else(|| format!("error.alias.no_match: {target}"))
}

#[tauri::command]
pub fn alias_list(state: State<'_, AppState>) -> Result<Vec<AliasView>, String> {
    let aliases = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store.aliases().map_err(|error| error.to_string())?
    };
    Ok(aliases
        .into_iter()
        .map(|entry| {
            let missing = !command_exists(&state, &entry.command_id);
            AliasView {
                title: title_for(&state, &entry.command_id),
                command_id: entry.command_id,
                alias: entry.alias,
                missing,
            }
        })
        .collect())
}

/// Resolves a target name to the command it points at, so the settings view can
/// show which application an alias will attach to.
#[tauri::command]
pub fn alias_resolve(
    state: State<'_, AppState>,
    target: String,
) -> Result<Option<TargetView>, String> {
    let target = target.trim();
    if target.is_empty() {
        return Ok(None);
    }
    match resolve_target(&state, target) {
        Ok(command_id) => Ok(Some(TargetView {
            title: title_for(&state, &command_id),
            command_id,
        })),
        Err(_) => Ok(None),
    }
}

/// Applies an alias edit.
///
/// The command id is confirmed by the interface before it is sent, so the
/// alias is never attached to a command that only looked similar. The write
/// happens in a single transaction: when it fails the previous alias stays
/// exactly as it was.
#[tauri::command]
pub fn alias_apply(
    app: AppHandle,
    state: State<'_, AppState>,
    alias: String,
    command_id: String,
    previous_command_id: Option<String>,
    previous_alias: Option<String>,
) -> Result<AliasView, String> {
    let alias = alias.trim().to_string();
    let command_id = command_id.trim().to_string();
    if alias.is_empty() || command_id.is_empty() {
        return Err("error.alias.both_empty".to_string());
    }
    if alias.chars().any(char::is_whitespace) {
        return Err("error.alias.spaces".to_string());
    }
    if alias.chars().count() > 40 {
        return Err("error.alias.too_long".to_string());
    }
    if !command_exists(&state, &command_id) {
        return Err(format!("error.alias.target_missing: {command_id}"));
    }

    let edit = flickdash_core::store::AliasEdit {
        command_id: command_id.clone(),
        alias: alias.clone(),
        previous_command_id,
        previous_alias,
    };
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        let outcome = store
            .apply_alias_edit(&edit, now_seconds())
            .map_err(|error| error.to_string())?;
        if let flickdash_core::store::AliasEditOutcome::Conflict { command_id } = outcome {
            let owner = title_for(&state, &command_id);
            return Err(format!("error.alias.taken: {owner}"));
        }
    }
    crate::state::refresh_aliases(&app)?;
    Ok(AliasView {
        title: title_for(&state, &command_id),
        command_id,
        alias,
        missing: false,
    })
}

#[tauri::command]
pub fn alias_remove(
    app: AppHandle,
    state: State<'_, AppState>,
    command_id: String,
    alias: String,
) -> Result<bool, String> {
    let removed = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .remove_alias(&command_id, &alias)
            .map_err(|error| error.to_string())?
    };
    crate::state::refresh_aliases(&app)?;
    if !removed {
        return Err(format!("error.alias.not_found: {alias}"));
    }
    Ok(true)
}

#[tauri::command]
pub fn link_list(state: State<'_, AppState>) -> Result<Vec<LinkView>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let links = store.links().map_err(|error| error.to_string())?;
    Ok(links
        .into_iter()
        .map(|link| {
            let error = flickdash_core::link::validate_target(&link.target)
                .err()
                .map(|error| error.to_string());
            LinkView {
                valid: error.is_none(),
                error,
                id: link.id,
                title: link.title,
                target: link.target,
            }
        })
        .collect())
}

#[tauri::command]
pub fn link_add(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
    target: String,
) -> Result<LinkView, String> {
    let title = title.trim().to_string();
    let target =
        flickdash_core::link::validate_target(&target).map_err(|error| error.to_string())?;
    if title.is_empty() {
        return Err("error.link.title_empty".to_string());
    }
    let link = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .add_link(&title, &target, now_seconds())
            .map_err(|error| error.to_string())?
    };
    crate::state::insert_link(&app, &link)?;
    Ok(LinkView {
        id: link.id,
        title: link.title,
        target: link.target,
        valid: true,
        error: None,
    })
}

/// Updates a link in place. The id is kept, so aliases that point at the link
/// stay attached after a rename.
#[tauri::command]
pub fn link_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: String,
    target: String,
) -> Result<LinkView, String> {
    let title = title.trim().to_string();
    let target =
        flickdash_core::link::validate_target(&target).map_err(|error| error.to_string())?;
    if title.is_empty() {
        return Err("error.link.title_empty".to_string());
    }
    let updated = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .update_link(&id, &title, &target)
            .map_err(|error| error.to_string())?
    };
    if !updated {
        return Err("error.link.not_found".to_string());
    }
    let link = flickdash_core::store::QuickLink {
        id: id.clone(),
        title: title.clone(),
        target: target.clone(),
        created_at: 0,
    };
    crate::state::insert_link(&app, &link)?;
    Ok(LinkView {
        id,
        title,
        target,
        valid: true,
        error: None,
    })
}

#[tauri::command]
pub fn link_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let removed = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store.remove_link(&id).map_err(|error| error.to_string())?
    };
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store is poisoned".to_string())?;
        store
            .remove_aliases_for_command(&id)
            .map_err(|error| error.to_string())?;
    }
    crate::state::remove_link(&app, &id)?;
    Ok(removed)
}

#[tauri::command]
pub fn history_list(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<HistoryView>, String> {
    let limit = limit.unwrap_or(10).clamp(1, 200);
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    let history = store
        .search_history(limit)
        .map_err(|error| error.to_string())?;
    Ok(history
        .into_iter()
        .map(|entry| HistoryView {
            query: entry.query,
            use_count: entry.use_count,
            last_used: entry.last_used,
        })
        .collect())
}

#[tauri::command]
pub fn history_remove(state: State<'_, AppState>, query: String) -> Result<bool, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .remove_search_history(&query)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn history_clear(state: State<'_, AppState>) -> Result<(), String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store is poisoned".to_string())?;
    store
        .clear_search_history()
        .map_err(|error| error.to_string())
}
