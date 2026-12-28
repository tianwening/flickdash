//! The app side of the Raycast import.
//!
//! Every rule of an import lives in `flickdash_core::raycast_import`: how a
//! file is read, how a record is classified, what a conflict means, what a plan
//! does and how it is undone. What is left here is the two things only the app
//! can do — reach the database and reach the index — plus the rule that keeps
//! a passphrase inside one call.
//!
//! Two boundaries matter and are enforced here rather than trusted:
//!
//! * A passphrase never becomes a `String` that outlives the command. It is
//!   turned into a [`Passphrase`] on the way in and dropped on the way out;
//!   `Passphrase` cannot be serialized and redacts itself in a debug format.
//! * A report never carries what the user wrote. The plan and its undo steps
//!   hold whole database rows, so they stay in the backend and are not
//!   `Serialize`; only [`ImportReport`], which carries identifiers, crosses.

use flickdash_core::command_hotkey::CommandHotkey;
use flickdash_core::store_registry::sha256_hex;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use crate::workspaces::{load_workspaces, write_workspaces};
use flickdash_core::raycast_import::{
    self, CommandCandidate, ConflictPolicy, ExistingData, ImportCategory, ImportOperation,
    ImportPlan, ImportPreview, ImportReport, ImportSink, Passphrase, UndoOperation,
};
use flickdash_core::snippet::{Snippet, SnippetOutcome};
use flickdash_core::store::{AliasEdit, AliasEditOutcome, AliasEntry, Store};
use tauri::{AppHandle, State};
use tauri::{Emitter, Manager};

use crate::state::{now_seconds, AppState};

/// How many finished reports are kept for a later query.
const REPORT_CACHE: usize = 8;

/// The reports of this session, newest last. A report is what the interface may
/// ask for again; it is not persisted, because it describes one run.
#[derive(Default)]
pub struct Reports {
    entries: Mutex<Vec<ImportReport>>,
}

impl Reports {
    fn remember(&self, report: ImportReport) -> ImportReport {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|entry| entry.id != report.id);
            entries.push(report.clone());
            while entries.len() > REPORT_CACHE {
                entries.remove(0);
            }
        }
        report
    }

    fn find(&self, id: &str) -> Option<ImportReport> {
        self.entries
            .lock()
            .ok()?
            .iter()
            .find(|report| report.id == id)
            .cloned()
    }
}

/// Writes one plan into the database.
///
/// Each step is one small transaction of the store, and each step carries the
/// undo that belongs to it. When a step fails, [`raycast_import::apply_plan`]
/// runs the undos of the steps that went through, newest first, so the store
/// ends where it started and the report says whether that worked.
struct StoreSink<'a> {
    store: &'a Store,
    now: i64,
}

impl StoreSink<'_> {
    /// Which command holds an alias right now, if any. Read back from the
    /// database rather than remembered, so an undo works even when the word
    /// moved more than once.
    fn owner_of(&self, alias: &str) -> Option<AliasEntry> {
        let wanted = alias.trim().to_lowercase();
        self.store
            .aliases()
            .ok()?
            .into_iter()
            .find(|row| row.alias.trim().to_lowercase() == wanted)
    }

    fn write_snippet(&self, snippet: &Snippet) -> Result<(), String> {
        match self
            .store
            .save_snippet(snippet)
            .map_err(|_| "error.database.read_only".to_string())?
        {
            SnippetOutcome::Saved { .. } => Ok(()),
            // A trigger belongs to one row, so the plan should have removed the
            // stored one first. Reaching this means the snapshot went stale.
            SnippetOutcome::Conflict { .. } => Err("error.import.keyword_taken".to_string()),
        }
    }

    fn write_link(&self, title: &str, target: &str) -> Result<(), String> {
        let stored = self
            .store
            .link_by_title(title)
            .map_err(|_| "error.database.unreadable".to_string())?;
        match stored {
            Some(row) => {
                self.store
                    .update_link(&row.id, title, target)
                    .map_err(|_| "error.import.link_write_failed".to_string())?;
                Ok(())
            }
            None => {
                self.store
                    .add_link(title, target, self.now)
                    .map_err(|_| "error.import.link_write_failed".to_string())?;
                Ok(())
            }
        }
    }

    fn write_alias(
        &self,
        command_id: &str,
        alias: &str,
        previous_command_id: Option<&str>,
    ) -> Result<(), String> {
        let edit = AliasEdit {
            command_id: command_id.to_string(),
            alias: alias.to_string(),
            previous_command_id: previous_command_id.map(str::to_string),
            previous_alias: previous_command_id.map(|_| alias.to_string()),
        };
        match self
            .store
            .apply_alias_edit(&edit, self.now)
            .map_err(|_| "error.import.alias_write_failed".to_string())?
        {
            AliasEditOutcome::Applied => Ok(()),
            AliasEditOutcome::Conflict { .. } => Err("error.import.alias_taken".to_string()),
        }
    }
}

impl ImportSink for StoreSink<'_> {
    fn apply(&mut self, operation: &ImportOperation) -> Result<(), String> {
        match operation {
            ImportOperation::SaveClipboard(entry) => {
                if !self
                    .store
                    .import_clipboard_text(entry)
                    .map_err(|_| "error.import.failed")?
                {
                    return Err("error.import.stale".into());
                }
                Ok(())
            }
            ImportOperation::SaveNote {
                id,
                content,
                pinned,
                timestamp,
            } => self
                .store
                .note_create_with_pin(id, content, None, *timestamp, *pinned)
                .map(|_| ())
                .map_err(|_| "error.notes.create_failed".into()),
            ImportOperation::SaveLayout(layout) => {
                let mut items = load_workspaces(self.store)?;
                if items.len() >= flickdash_core::workspace::MAX_WORKSPACES
                    || items.iter().any(|item| {
                        item.id == layout.id
                            || item.name.to_lowercase() == layout.name.to_lowercase()
                    })
                {
                    return Err("error.import.stale".into());
                }
                items.push(layout.clone());
                write_workspaces(self.store, &items)
            }
            ImportOperation::SaveHotkey {
                command_id,
                shortcut,
            } => {
                if self
                    .store
                    .get_command_hotkey(command_id)
                    .map_err(|_| "error.database.unreadable")?
                    .is_some()
                {
                    return Err("error.import.stale".into());
                }
                self.store
                    .upsert_command_hotkey(&CommandHotkey {
                        command_id: command_id.clone(),
                        shortcut: shortcut.clone(),
                        enabled: true,
                        updated_at: self.now,
                    })
                    .map_err(|_| "error.database.read_only".into())
            }
            ImportOperation::SaveFavorite { command_id } => {
                if self
                    .store
                    .favorites()
                    .map_err(|_| "error.database.unreadable")?
                    .contains(command_id)
                {
                    return Err("error.import.stale".into());
                }
                self.store
                    .favorite_toggle(command_id, self.now)
                    .map(|_| ())
                    .map_err(|_| "error.database.read_only".into())
            }
            ImportOperation::SaveSnippet {
                snippet,
                replaced_id,
            } => {
                // One trigger, one row: the stored row has to go before the new
                // one can take the trigger. Both steps belong to this operation
                // and the undo puts the stored row back.
                if let Some(id) = replaced_id {
                    self.store
                        .remove_snippet(id)
                        .map_err(|_| "error.import.snippet_delete_failed".to_string())?;
                }
                self.write_snippet(snippet)
            }
            ImportOperation::SaveLink { title, target } => self.write_link(title, target),
            ImportOperation::SaveAlias {
                command_id,
                alias,
                previous_command_id,
            } => self.write_alias(command_id, alias, previous_command_id.as_deref()),
        }
    }

    fn revert(&mut self, operation: &UndoOperation) -> Result<(), String> {
        match operation {
            UndoOperation::RemoveClipboard { id } => self
                .store
                .remove_clipboard(id)
                .map(|_| ())
                .map_err(|_| "error.database.read_only".into()),
            UndoOperation::RemoveNote { id } => self
                .store
                .note_delete(id)
                .map(|_| ())
                .map_err(|_| "error.database.read_only".into()),
            UndoOperation::RemoveLayout { id } => {
                let mut items = load_workspaces(self.store)?;
                items.retain(|item| item.id != *id);
                write_workspaces(self.store, &items)
            }
            UndoOperation::RemoveHotkey { command_id } => self
                .store
                .delete_command_hotkey(command_id)
                .map(|_| ())
                .map_err(|_| "error.database.read_only".into()),
            UndoOperation::RemoveFavorite { command_id } => self
                .store
                .favorite_toggle(command_id, self.now)
                .map(|_| ())
                .map_err(|_| "error.database.read_only".into()),
            UndoOperation::RemoveSnippet { id } => {
                self.store
                    .remove_snippet(id)
                    .map_err(|_| "error.import.snippet_delete_failed".to_string())?;
                Ok(())
            }
            UndoOperation::RestoreSnippet {
                inserted_id,
                previous,
            } => {
                self.store
                    .remove_snippet(inserted_id)
                    .map_err(|_| "error.import.snippet_delete_failed".to_string())?;
                self.write_snippet(previous)
            }
            UndoOperation::RemoveLink { id } => {
                self.store
                    .remove_link(id)
                    .map_err(|_| "error.import.link_delete_failed".to_string())?;
                Ok(())
            }
            UndoOperation::RestoreLink { previous } => {
                self.store
                    .update_link(&previous.id, &previous.title, &previous.target)
                    .map_err(|_| "error.import.link_restore_failed".to_string())?;
                Ok(())
            }
            UndoOperation::RemoveAlias { alias } => match self.owner_of(alias) {
                Some(row) => {
                    self.store
                        .remove_alias(&row.command_id, &row.alias)
                        .map_err(|_| "error.import.alias_delete_failed".to_string())?;
                    Ok(())
                }
                // Already detached by an earlier step of the same undo.
                None => Ok(()),
            },
            UndoOperation::RestoreAlias { command_id, alias } => {
                // One word points at one command, so the undo has to end with
                // the word here and nowhere else.
                if let Some(row) = self.owner_of(alias) {
                    if row.command_id != *command_id {
                        self.store
                            .remove_alias(&row.command_id, &row.alias)
                            .map_err(|_| "error.import.alias_unbind_failed".to_string())?;
                    }
                }
                self.store
                    .set_alias(command_id, alias, self.now)
                    .map_err(|_| "error.import.alias_restore_failed".to_string())?;
                Ok(())
            }
        }
    }
}

/// One snapshot of everything an import is compared against.
///
/// The classification and the plan are both built from this value, so a record
/// is never planned against a database that has moved on since the preview.
fn existing(
    state: &AppState,
    parsed: &raycast_import::ParsedExport,
) -> Result<ExistingData, String> {
    let candidates: Vec<CommandCandidate> = state
        .index
        .read()
        .map_err(|_| "error.index.unavailable".to_string())?
        .commands()
        .iter()
        .map(CommandCandidate::from)
        .collect();
    let store = state
        .store
        .lock()
        .map_err(|_| "error.database.unavailable".to_string())?;
    let mut existing = ExistingData::new();
    existing.with_snippets(
        &store
            .snippets()
            .map_err(|_| "error.import.read_snippets_failed".to_string())?,
    );
    existing.with_links(
        &store
            .links()
            .map_err(|_| "error.import.read_links_failed".to_string())?,
    );
    existing.with_aliases(
        &store
            .aliases()
            .map_err(|_| "error.import.read_aliases_failed".to_string())?,
    );
    existing.bindings = current_bindings(&store)?;
    existing.personal = current_personal(&store, |category| {
        parsed.personal.iter().any(|(kind, _)| *kind == category)
    })?;
    existing.with_commands(candidates);
    Ok(existing)
}

fn current_personal(
    store: &Store,
    include: impl Fn(ImportCategory) -> bool,
) -> Result<raycast_import::CurrentPersonal, String> {
    let mut current = raycast_import::CurrentPersonal::default();
    if include(ImportCategory::Clipboard) {
        current.clips = store
            .clipboard_inventory()
            .map_err(|_| "error.database.unreadable")?
            .into_iter()
            .collect();
    }
    if include(ImportCategory::Notes) {
        for note in store.notes().map_err(|_| "error.database.unreadable")? {
            current.remember_note(note.id, &note.content);
        }
    }
    if include(ImportCategory::Layouts) {
        for layout in load_workspaces(store)? {
            current
                .layouts
                .insert(layout.name.to_lowercase(), layout.id);
        }
    }
    Ok(current)
}

fn current_bindings(store: &Store) -> Result<raycast_import::CurrentBindings, String> {
    Ok(raycast_import::CurrentBindings {
        launcher: store
            .get_setting("hotkey")
            .map_err(|_| "error.database.unreadable")?
            .unwrap_or_else(|| crate::DEFAULT_HOTKEY.into()),
        favorites: store.favorites().map_err(|_| "error.database.unreadable")?,
        hotkeys: store
            .list_command_hotkeys()
            .map_err(|_| "error.database.unreadable")?,
        windows: cfg!(windows),
    })
}

/// What the interface asked for, with the password held only for this call.
struct Request {
    path: String,
    categories: Vec<ImportCategory>,
    policy: ConflictPolicy,
}

fn parse_request(
    path: String,
    categories: Option<Vec<String>>,
    policy: Option<String>,
) -> Result<Request, String> {
    let categories = match categories {
        None => vec![
            ImportCategory::Snippets,
            ImportCategory::Quicklinks,
            ImportCategory::Aliases,
        ],
        Some(names) => {
            let mut selected = Vec::new();
            for name in names {
                let category = ImportCategory::parse(&name)
                    .ok_or_else(|| format!("error.import.unknown_category: {name}"))?;
                if !selected.contains(&category) {
                    selected.push(category);
                }
            }
            if selected.is_empty() {
                return Err("error.import.no_category".into());
            }
            selected
        }
    };
    let policy = match policy {
        None => ConflictPolicy::default(),
        Some(name) => ConflictPolicy::parse(&name)
            .ok_or_else(|| format!("error.import.unknown_policy: {name}"))?,
    };
    Ok(Request {
        path,
        categories,
        policy,
    })
}

/// Reads and classifies a file, using the password for this call only.
///
/// The password never becomes a value that outlives the call: it is turned
/// into a [`Passphrase`], which hands its text to one closure and redacts
/// itself everywhere else. The snapshot of the database is read once, so the
/// preview and the plan built from it describe the same rows.
fn with_analysis<T>(
    app: &AppHandle,
    request: &Request,
    passphrase: Option<String>,
    use_it: impl FnOnce(&raycast_import::Analysis, &ExistingData) -> Result<T, String>,
) -> Result<T, String> {
    if request.path.trim().is_empty() {
        return Err("error.import.no_file".into());
    }
    let (file_name, bytes) =
        raycast_import::read_export(Path::new(&request.path)).map_err(|error| error.to_string())?;
    let secret = passphrase.map(Passphrase::new);
    let parsed = raycast_import::parse_export_with_passphrase(&file_name, &bytes, secret.as_ref())
        .map_err(|error| match error {
            raycast_import::ImportError::EncryptedArchive
                if bytes.starts_with(b"RAYCFG3\n")
                    && secret.as_ref().map_or(true, Passphrase::is_empty) =>
            {
                "error.import.passphrase_required".into()
            }
            raycast_import::ImportError::UnrecognizedShape(_) => {
                "error.import.unknown_structure".into()
            }
            other => other.to_string(),
        })?;
    drop(secret);
    let mut snapshot = existing(&app.state::<AppState>(), &parsed)?;
    if parsed
        .personal
        .iter()
        .any(|(kind, _)| *kind == ImportCategory::Clipboard)
    {
        snapshot.personal.policy = crate::tools::clip_privacy_get(app.state())?.policy;
    }
    let mut analysis =
        raycast_import::analyze_parsed(&file_name, &parsed, &snapshot, now_seconds())
            .map_err(|error| error.to_string())?;
    analysis.preview.id = preview_token(&bytes, &analysis)?;
    use_it(&analysis, &snapshot)
}

// Bind confirmation to both the source bytes and the resolved command IDs.
// Timestamps and generated snippet IDs change on every parse and are excluded.
fn preview_token(bytes: &[u8], analysis: &raycast_import::Analysis) -> Result<String, String> {
    let rows: Vec<_> = analysis
        .candidates
        .iter()
        .map(|row| {
            let target = match &row.operation {
                Some(
                    ImportOperation::SaveHotkey { command_id, .. }
                    | ImportOperation::SaveFavorite { command_id }
                    | ImportOperation::SaveAlias { command_id, .. },
                ) => Some(command_id),
                _ => None,
            };
            (row.category, &row.key, row.status, target)
        })
        .collect();
    let token =
        serde_json::to_vec(&(sha256_hex(bytes), rows)).map_err(|_| "error.import.failed")?;
    Ok(format!("preview:{}", sha256_hex(&token)))
}

/// What a file would change, without changing it.
pub fn preview_for(
    app: &AppHandle,
    path: String,
    passphrase: Option<String>,
) -> Result<ImportPreview, String> {
    let request = parse_request(path, None, None)?;
    with_analysis(app, &request, passphrase, |analysis, _snapshot| {
        Ok(analysis.preview.clone())
    })
}

/// `raycast_import_pick_file`: opens a native file dialog for `.rayconfig` or `.json`.
#[tauri::command]
pub async fn raycast_import_pick_file(app: AppHandle) -> Option<String> {
    let _dialog_guard = crate::state::NativeDialogGuard::acquire(&app);
    rfd::AsyncFileDialog::new()
        .add_filter("Raycast", &["rayconfig", "json"])
        .pick_file()
        .await
        .map(|handle| handle.path().to_string_lossy().to_string())
}

/// `raycast_import_preview`: what a file would change, without changing it.
#[tauri::command]
pub async fn raycast_import_preview(
    app: AppHandle,
    path: String,
    passphrase: Option<String>,
) -> Result<ImportPreview, String> {
    tauri::async_runtime::spawn_blocking(move || preview_for(&app, path, passphrase))
        .await
        .map_err(|error| format!("error.import.failed: {error}"))?
}

/// Writes the categories the user ticked, and reports what happened.
pub fn commit_for(
    app: &AppHandle,
    preview_id: String,
    path: String,
    passphrase: Option<String>,
    categories: Option<Vec<String>>,
    policy: Option<String>,
) -> Result<ImportReport, String> {
    let state = app.state::<AppState>();
    let request = parse_request(path, categories, policy)?;
    with_analysis(app, &request, passphrase, |analysis, snapshot| {
        if analysis.preview.id != preview_id {
            return Err("error.import.stale".into());
        }
        let plan = raycast_import::build_plan(
            analysis,
            snapshot,
            &request.categories,
            request.policy,
            now_seconds(),
        );
        commit(app, &state, plan, snapshot)
    })
}

/// `raycast_import_commit`: writes the categories the user ticked.
#[tauri::command]
pub async fn raycast_import_commit(
    app: AppHandle,
    preview_id: String,
    path: String,
    passphrase: Option<String>,
    categories: Option<Vec<String>>,
    policy: Option<String>,
) -> Result<ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let reports = app.state::<Reports>();
        let report = commit_for(&app, preview_id, path, passphrase, categories, policy)?;
        // New rows have to reach the index before the launcher can find them, and
        // an alias has to reach the commands it now answers to.
        if report.created > 0 || report.updated > 0 {
            if report.committed && report.selected_categories.contains(&ImportCategory::Notes) {
                let _ = app.emit("notes://changed", ());
            }
            let _ = crate::state::refresh_aliases(&app);
            let _ = crate::state::rebuild_index(&app);
        }
        Ok(reports.remember(report))
    })
    .await
    .map_err(|error| format!("error.import.failed: {error}"))?
}

/// `raycast_import_report`: reads back a report of this session.
#[tauri::command]
pub fn raycast_import_report(
    reports: State<'_, Reports>,
    id: String,
) -> Result<Option<ImportReport>, String> {
    Ok(reports.find(&id))
}

// Reserve shortcuts outside all database locks. A reserved shortcut is inert
// until the complete import succeeds. OS conflicts skip only the affected row.
fn reserve_shortcuts(plan: &mut ImportPlan, mut reserve: impl FnMut(&str, &str) -> bool) {
    plan.operations.retain(|row| {
        let ImportOperation::SaveHotkey {
            command_id,
            shortcut,
        } = &row.operation
        else {
            return true;
        };
        if reserve(command_id, shortcut) {
            return true;
        }
        plan.skipped.push(raycast_import::ReportEntry {
            category: row.category,
            key: row.key.clone(),
            outcome: raycast_import::ReportOutcome::Skipped,
            reason: Some("import.binding.unavailable".into()),
        });
        false
    });
}

fn commit(
    app: &AppHandle,
    state: &AppState,
    mut plan: ImportPlan,
    snapshot: &ExistingData,
) -> Result<ImportReport, String> {
    let active = Arc::new(AtomicBool::new(false));
    reserve_shortcuts(&mut plan, |id, spec| {
        crate::command_hotkey::reserve_command_hotkey(app, spec, id.into(), active.clone()).is_ok()
    });
    let result = (|| {
        let store = state
            .store
            .lock()
            .map_err(|_| "error.database.unavailable")?;
        // The index rebuild owns the store before requesting a write lock.
        // Never wait here for another reader/writer while holding the store.
        let index = state.index.try_read().map_err(|_| "error.import.stale")?;
        let selected = |category| plan.selected_categories.contains(&category);
        let current = current_personal(&store, selected)?;
        if (selected(ImportCategory::Clipboard)
            && (current.clips != snapshot.personal.clips
                || crate::tools::clip_privacy_get(app.state())?.policy != snapshot.personal.policy))
            || (selected(ImportCategory::Layouts) && current.layouts != snapshot.personal.layouts)
            || (selected(ImportCategory::Notes)
                && (current.note_ids != snapshot.personal.note_ids
                    || current.note_contents != snapshot.personal.note_contents))
            || current_bindings(&store)? != snapshot.bindings
            || store
                .links()
                .map_err(|_| "error.import.read_links_failed")?
                != snapshot.links
            || store
                .snippets()
                .map_err(|_| "error.import.read_snippets_failed")?
                != snapshot.snippets
            || store
                .aliases()
                .map_err(|_| "error.import.read_aliases_failed")?
                != snapshot.alias_rows
            || plan.operations.iter().any(|row| match &row.operation {
                ImportOperation::SaveHotkey { command_id, .. }
                | ImportOperation::SaveFavorite { command_id }
                | ImportOperation::SaveAlias { command_id, .. } => index.find(command_id).is_none(),
                _ => false,
            })
        {
            return Err("error.import.stale".into());
        }
        let mut sink = StoreSink {
            store: &store,
            now: now_seconds(),
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, now_seconds());
        active.store(report.committed, Ordering::Release);
        Ok(report)
    })();
    if !active.load(Ordering::Acquire) {
        let mut failed = false;
        for row in &plan.operations {
            if let ImportOperation::SaveHotkey { shortcut, .. } = &row.operation {
                failed |= crate::command_hotkey::unregister_command_hotkey(app, shortcut).is_err();
            }
        }
        if failed {
            return Err("error.import.release_failed".into());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::model::{Command, CommandKind, CommandPayload};
    use flickdash_core::raycast_import::{analyze, build_plan};
    use flickdash_core::snippet::Snippet;

    const NOW: i64 = 1_766_000_000;

    /// A synthetic command an alias may point at.
    fn command(id: &str, title: &str) -> Command {
        Command {
            id: id.to_string(),
            kind: CommandKind::App,
            title: title.to_string(),
            subtitle: None,
            keywords: Vec::new(),
            aliases: Vec::new(),
            payload: CommandPayload::App {
                path: format!("/Applications/{title}.app"),
                bundle_id: None,
            },
        }
    }

    fn existing_of(store: &Store, commands: Vec<Command>) -> ExistingData {
        let mut existing = ExistingData::new();
        existing.personal = current_personal(store, |_| true).unwrap();
        existing
            .with_snippets(&store.snippets().expect("snippets"))
            .with_links(&store.links().expect("links"))
            .with_aliases(&store.aliases().expect("aliases"))
            .with_commands(commands.iter().map(CommandCandidate::from).collect());
        existing
    }

    fn plan_of(
        store: &Store,
        source: &str,
        commands: Vec<Command>,
        policy: ConflictPolicy,
    ) -> ImportPlan {
        let existing = existing_of(store, commands);
        let analysis = analyze("export.json", source.as_bytes(), &existing, NOW).expect("analyze");
        build_plan(&analysis, &existing, &ImportCategory::all(), policy, NOW)
    }

    #[test]
    fn bindings_are_ordered_reversible_and_registration_failure_is_local() {
        let store = Store::open_in_memory().unwrap();
        store.favorite_toggle("app:first", NOW).unwrap();
        let source =
            r#"{"favorites":["Beta","Alpha","Beta"],"hotkeys":{"Alpha":"alt+1","Beta":"alt+2"}}"#;
        let commands = vec![command("app:a", "Alpha"), command("app:b", "Beta")];
        let mut plan = plan_of(&store, source, commands.clone(), ConflictPolicy::Skip);
        assert!(store.list_command_hotkeys().unwrap().is_empty());
        assert_eq!(store.favorites().unwrap(), ["app:first"]);
        let mut calls = Vec::new();
        reserve_shortcuts(&mut plan, |id, key| {
            calls.push((id.to_owned(), key.to_owned()));
            id == "app:b"
        });
        assert_eq!(calls.len(), 2);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert_eq!((report.created, report.skipped), (3, 2));
        assert_eq!(store.favorites().unwrap(), ["app:first", "app:b", "app:a"]);
        assert_eq!(store.list_command_hotkeys().unwrap()[0].shortcut, "alt+2");
        let mut data = existing_of(&store, commands);
        data.bindings = current_bindings(&store).unwrap();
        let again = analyze("export.json", source.as_bytes(), &data, NOW).unwrap();
        assert_eq!(again.preview.summary(ImportCategory::Hotkeys).duplicates, 1);
        assert_eq!(
            again.preview.summary(ImportCategory::Favorites).duplicates,
            3
        );
        for step in plan.rollback_steps() {
            sink.revert(step).unwrap();
        }
        assert_eq!(store.favorites().unwrap(), ["app:first"]);
        assert!(store.list_command_hotkeys().unwrap().is_empty());
    }

    #[test]
    fn preview_token_detects_changed_file_and_same_title_remapping() {
        let store = Store::open_in_memory().unwrap();
        let bytes = br#"{"hotkeys":{"Alpha":"alt+1"}}"#;
        let token = |id: &str, time| {
            let data = existing_of(&store, vec![command(id, "Alpha")]);
            let a = analyze("a.json", bytes, &data, time).unwrap();
            preview_token(bytes, &a).unwrap()
        };
        assert_eq!(token("app:a", 1), token("app:a", 2));
        assert_ne!(token("app:a", 1), token("app:b", 1));
        let a = analyze("a.json", bytes, &ExistingData::new(), 1).unwrap();
        assert_ne!(
            preview_token(bytes, &a).unwrap(),
            preview_token(b"changed", &a).unwrap()
        );
    }

    const PERSONAL: &str = r#"{
        "clipboardHistory": {"items":[
            {"type":"text", "text":"fixture-clip", "pinned":true},
            {"text":"fixture-clip"}, {"type":"image","text":"ignored"},
            {"text":"blocked","sourceApp":{"bundleIdentifier":"com.bitwarden.desktop"}},
            {"text":"blocked","isSensitive":true}
        ]},
        "notes":[{"id":"a","title":"fixture-title","markdown":"fixture-body","isPinned":true},
                 {"content":"fixture-title\nfixture-body"}, {"content":{"html":"ignored"}}],
        "windowLayouts":[{"name":"Desk","windows":[{"bundleIdentifier":"test.editor","position":"rightHalf"}]},
                         {"name":"desk","windows":[{"appKey":"test.browser","position":"leftHalf"}]}],
        "nodeExtensions":[{"name":"sample","preferences":{"notes":[{"text":"ignored"}]}}]
    }"#;

    #[test]
    fn personal_data_round_trips_without_leaking_or_overwriting() {
        use ImportCategory::*;
        let store = Store::open_in_memory().unwrap();
        let data = existing_of(&store, vec![]);
        let a = analyze("fixture.json", PERSONAL.as_bytes(), &data, NOW).unwrap();
        assert_eq!(a.preview.summary(Clipboard).unsupported, 3);
        assert_eq!(a.preview.summary(Clipboard).duplicates, 1);
        assert_eq!(a.preview.summary(Notes).duplicates, 1);
        assert_eq!(a.preview.summary(Layouts).conflicts, 1);
        assert_eq!(a.preview.extension_count, 1);
        let preview = serde_json::to_string(&a.preview).unwrap();
        let only_notes = build_plan(&a, &data, &[Notes], ConflictPolicy::Skip, NOW);
        assert_eq!(only_notes.len(), 1);
        assert_eq!(only_notes.operations[0].category, Notes);
        assert_eq!(current_personal(&store, |_| true).unwrap(), data.personal);
        let plan = plan_of(&store, PERSONAL, vec![], ConflictPolicy::Overwrite);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed);
        assert_eq!((report.created, report.updated), (3, 0));
        let json = serde_json::to_string(&report).unwrap();
        for hidden in [
            "fixture-title",
            "fixture-clip",
            "fixture-body",
            "bitwarden",
            "blocked",
            "ignored",
        ] {
            assert!(!preview.contains(hidden) && !json.contains(hidden));
        }
        let notes = store.notes().unwrap();
        assert_eq!(notes[0].content, "fixture-title\nfixture-body");
        assert!(notes[0].pinned);
        let clips = store.clipboard_history(10).unwrap();
        assert_eq!(clips[0].text.as_deref(), Some("fixture-clip"));
        assert!(clips[0].pinned);
        assert_eq!(load_workspaces(&store).unwrap()[0].name, "Desk");
        assert!(plan_of(&store, PERSONAL, vec![], ConflictPolicy::Skip).is_empty());
        for step in plan.rollback_steps() {
            sink.revert(step).unwrap();
        }
        assert_eq!(current_personal(&store, |_| true).unwrap(), data.personal);
    }

    #[test]
    fn import_failure_undoes_insertions_and_preserves_original_rows() {
        use flickdash_core::clipboard::{ClipboardEntry, ClipboardLimits};
        let store = Store::open_in_memory().unwrap();
        let limits = ClipboardLimits::default();
        let local = ClipboardEntry::text("z".repeat(limits.max_bytes - 1), NOW);
        store.push_clipboard(local.clone(), &limits, NOW).unwrap();
        let a = plan_of(
            &store,
            r#"{"clipboardHistory":["too long","a","b"]}"#,
            vec![],
            ConflictPolicy::Skip,
        );
        assert_eq!(a.len(), 1);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        assert!(raycast_import::apply_plan(&a, &mut sink, NOW).committed);
        assert!(store.clipboard_history(10).unwrap().contains(&local));
        let before = current_personal(&store, |_| true).unwrap();
        let mut plan = plan_of(&store, PERSONAL, vec![], ConflictPolicy::Skip);
        assert_eq!(plan.len(), 2);
        plan.operations.push(plan.operations[1].clone());
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.rolled_back && !report.committed);
        assert_eq!(current_personal(&store, |_| true).unwrap(), before);
    }

    /// The app sink writes a whole export into a real database, and the rows
    /// are there afterwards: searchable by trigger, valid as a link target and
    /// attached to the command an alias named.
    #[test]
    fn the_store_sink_persists_every_category() {
        let store = Store::open_in_memory().expect("store");
        let source = r#"{"snippets":[{"keyword":";sig","name":"签名","text":"你好 {cursor}{date}"}],
                         "quicklinks":[{"name":"文档","url":"https://example.com/docs"}],
                         "aliases":{"gh":"GitHub Desktop"}}"#;
        let plan = plan_of(
            &store,
            source,
            vec![command("app:github", "GitHub Desktop")],
            ConflictPolicy::Skip,
        );
        assert_eq!(plan.len(), 3);

        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(report.failed, 0);
        assert_eq!(report.created, 3);

        let library = store.snippet_library().expect("library");
        let snippet = library
            .by_keyword(";SIG")
            .expect("trigger is case insensitive");
        let expansion = snippet
            .expand(&flickdash_core::snippet::ExpansionContext::new().with_date("2026-12-21"));
        assert_eq!(expansion.text, "你好 2026-12-21");

        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert!(flickdash_core::link::is_valid(&links[0].target));

        let aliases = store.aliases().expect("aliases");
        assert_eq!(aliases.len(), 1);
        assert_eq!(aliases[0].command_id, "app:github");
    }

    /// An overwrite replaces the stored row, and the undo puts the stored one
    /// back with its own id: a trigger belongs to one row, so the undo has to
    /// remove the imported row first and write the previous one second.
    #[test]
    fn an_overwrite_is_reverted_to_the_row_that_was_there() {
        let store = Store::open_in_memory().expect("store");
        let original = Snippet::new(
            "签名".to_string(),
            ";sig".to_string(),
            "旧内容".to_string(),
            NOW,
        )
        .expect("snippet");
        store.save_snippet(&original).expect("saved");

        let source = r#"{"snippets":[{"keyword":";sig","name":"签名","text":"新内容"}]}"#;
        let plan = plan_of(&store, source, Vec::new(), ConflictPolicy::Overwrite);
        assert_eq!(plan.len(), 1);

        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        let library = store.snippet_library().expect("library");
        assert_eq!(library.by_keyword(";sig").expect("row").body, "新内容");

        // Every undo step of the plan is run by hand, the way `apply_plan`
        // does it when a later step fails.
        for planned in plan.operations.iter().rev() {
            sink.revert(&planned.undo).expect("revert");
        }
        let library = store.snippet_library().expect("library");
        assert_eq!(library.by_keyword(";sig").expect("row").body, "旧内容");
        assert_eq!(library.len(), 1);
    }

    /// A link title is updated in place, so its id survives and the undo can
    /// put the previous target back without touching any other row.
    #[test]
    fn reverting_a_link_keeps_its_id_and_restores_its_target() {
        let store = Store::open_in_memory().expect("store");
        let stored = store
            .add_link("文档", "https://example.com/old", NOW)
            .expect("link");

        let source = r#"{"quicklinks":[{"name":"文档","url":"https://example.com/new"}]}"#;
        let plan = plan_of(&store, source, Vec::new(), ConflictPolicy::Overwrite);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "https://example.com/new");

        sink.revert(&plan.operations[0].undo).expect("revert");
        let links = store.links().expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].id, stored.id);
        assert_eq!(links[0].target, "https://example.com/old");
    }

    /// An undo of a moved alias has to end with the word on the command that
    /// held it before, and on nothing else.
    #[test]
    fn reverting_a_moved_alias_leaves_the_word_on_one_command() {
        let store = Store::open_in_memory().expect("store");
        store.set_alias("app:other", "gh", NOW).expect("alias");
        let commands = vec![
            command("app:github", "GitHub Desktop"),
            command("app:other", "Other"),
        ];

        let source = r#"{"aliases":{"gh":"GitHub Desktop"}}"#;
        let plan = plan_of(&store, source, commands, ConflictPolicy::Overwrite);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&plan, &mut sink, NOW);
        assert!(report.committed, "{report:?}");
        assert_eq!(sink.owner_of("gh").expect("owner").command_id, "app:github");

        sink.revert(&plan.operations[0].undo).expect("revert");
        let rows = store.aliases().expect("aliases");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].command_id, "app:other");
        assert_eq!(rows[0].alias, "gh");
    }

    /// Importing the same file twice writes nothing the second time: the
    /// fingerprints of the stored rows are what make a repeat a duplicate.
    #[test]
    fn a_second_import_of_the_same_file_writes_nothing() {
        let store = Store::open_in_memory().expect("store");
        let source = r#"{"snippets":[{"keyword":";sig","name":"签名","text":"你好"}],
                         "quicklinks":[{"name":"文档","url":"https://example.com/docs"}]}"#;
        let first = plan_of(&store, source, Vec::new(), ConflictPolicy::Skip);
        let mut sink = StoreSink {
            store: &store,
            now: NOW,
        };
        let report = raycast_import::apply_plan(&first, &mut sink, NOW);
        assert_eq!(report.created, 2);

        let second = plan_of(&store, source, Vec::new(), ConflictPolicy::Skip);
        assert_eq!(second.len(), 0);
        let report = raycast_import::apply_plan(&second, &mut sink, NOW);
        assert_eq!(report.created, 0);
        assert_eq!(report.skipped, 2);
        assert_eq!(store.snippet_library().expect("library").len(), 1);
        assert_eq!(store.links().expect("links").len(), 1);
    }

    /// The reports are kept for the session, newest last, and a list that grew
    /// past the bound drops the oldest rather than growing without end.
    #[test]
    fn reports_are_kept_for_the_session_and_bounded() {
        let reports = Reports::default();
        let report = |id: &str| ImportReport {
            id: id.to_string(),
            preview_id: String::new(),
            source_file: "export.json".to_string(),
            policy: ConflictPolicy::Skip,
            selected_categories: Vec::new(),
            created: 0,
            updated: 0,
            skipped: 0,
            failed: 0,
            committed: true,
            rolled_back: false,
            rollback_error: None,
            entries: Vec::new(),
            finished_at: NOW,
        };
        for index in 0..REPORT_CACHE + 3 {
            reports.remember(report(&format!("import:{index}")));
        }
        assert!(reports.find("import:0").is_none());
        assert!(reports
            .find(&format!("import:{}", REPORT_CACHE + 2))
            .is_some());
        assert_eq!(reports.entries.lock().expect("entries").len(), REPORT_CACHE);
    }

    /// A request is only accepted with categories and a policy the core knows.
    #[test]
    fn unknown_categories_and_policies_are_refused() {
        assert!(parse_request("export.json".into(), Some(vec!["unknown".into()]), None).is_err());
        assert!(parse_request("export.json".into(), Some(vec![]), None).is_err());
        assert!(parse_request("export.json".into(), None, Some("merge".into())).is_err());
        let request = parse_request(
            "export.json".into(),
            Some(vec!["snippets".into(), "snippets".into()]),
            Some("rename".into()),
        )
        .expect("valid");
        assert_eq!(request.categories, vec![ImportCategory::Snippets]);
        assert_eq!(request.policy, ConflictPolicy::Rename);
        // Legacy callers never opt in to global shortcuts implicitly.
        let request = parse_request("export.json".into(), None, None).expect("valid");
        assert_eq!(request.categories.len(), 3);
        assert_eq!(request.policy, ConflictPolicy::Skip);
    }
}
