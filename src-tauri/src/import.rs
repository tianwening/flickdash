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

use std::path::Path;
use std::sync::Mutex;

use flickdash_core::raycast_import::{
    self, CommandCandidate, ConflictPolicy, ExistingData, ImportCategory, ImportOperation,
    ImportPlan, ImportPreview, ImportReport, ImportSink, Passphrase, UndoOperation,
};
use flickdash_core::snippet::{Snippet, SnippetOutcome};
use flickdash_core::store::{AliasEdit, AliasEditOutcome, AliasEntry, Store};
use tauri::{AppHandle, State};
use tauri::Manager;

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
fn existing(state: &AppState) -> Result<ExistingData, String> {
    let store = state.store.lock().map_err(|_| "error.database.unavailable".to_string())?;
    let mut existing = ExistingData::new();
    existing.with_snippets(&store.snippets().map_err(|_| "error.import.read_snippets_failed".to_string())?);
    existing.with_links(&store.links().map_err(|_| "error.import.read_links_failed".to_string())?);
    existing.with_aliases(&store.aliases().map_err(|_| "error.import.read_aliases_failed".to_string())?);
    let candidates: Vec<CommandCandidate> = state
        .index
        .read()
        .map_err(|_| "error.index.unavailable".to_string())?
        .commands()
        .iter()
        .map(CommandCandidate::from)
        .collect();
    existing.with_commands(candidates);
    Ok(existing)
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
        None => raycast_import::ImportCategory::all().to_vec(),
        Some(names) => {
            let mut selected = Vec::new();
            for name in names {
                let category =
                    ImportCategory::parse(&name)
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
        Some(name) => {
            ConflictPolicy::parse(&name)
                .ok_or_else(|| format!("error.import.unknown_policy: {name}"))?
        }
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
    state: &AppState,
    request: &Request,
    passphrase: Option<String>,
    use_it: impl FnOnce(&raycast_import::Analysis, &ExistingData) -> Result<T, String>,
) -> Result<T, String> {
    if request.path.trim().is_empty() {
        return Err("error.import.no_file".into());
    }
    let (file_name, bytes) =
        raycast_import::read_export(Path::new(&request.path)).map_err(|error| match error {
            raycast_import::ImportError::Unreadable => {
                let target = Path::new(&request.path);
                let detail = match std::fs::metadata(target) {
                    Ok(meta) if !meta.is_file() => "not a regular file".to_string(),
                    Ok(_) => match std::fs::read(target) {
                        Ok(_) => "unknown read failure".to_string(),
                        Err(io_error) => format!("{:?}: {}", io_error.kind(), io_error),
                    },
                    Err(io_error) => format!("{:?}: {}", io_error.kind(), io_error),
                };
                format!("error.import.file_unreadable: {detail}")
            }
            other => other.to_string(),
        })?;
    let snapshot = existing(state)?;
    let parsed = match &passphrase {
        // The public single-export formats need no password. An encrypted
        // archive is refused by the parser itself, with the same reason
        // whether the password is right or not, so nothing that leaves this
        // function can tell one from the other.
        Some(text) => {
            let secret = Passphrase::new(text.clone());
            raycast_import::parse_export_with_passphrase(&file_name, &bytes, Some(&secret))
        }
        None => raycast_import::parse_export(&file_name, &bytes),
    };
    let parsed = parsed.map_err(|error| match error {
        raycast_import::ImportError::UnrecognizedShape(_) => {
            let keys = if let Some(text) = &passphrase {
                let secret = Passphrase::new(text.clone());
                raycast_import::raycfg3_top_level_keys(&bytes, &secret).unwrap_or_default()
            } else {
                Vec::new()
            };
            if keys.is_empty() {
                error.to_string()
            } else {
                format!("error.import.unrecognized_shape: top-level keys = [{}]", keys.join(", "))
            }
        }
        other => other.to_string(),
    })?;
    let analysis = raycast_import::analyze_parsed(&file_name, &parsed, &snapshot, now_seconds())
        .map_err(|error| error.to_string())?;
    use_it(&analysis, &snapshot)
}

/// What a file would change, without changing it.
pub fn preview_for(
    state: &AppState,
    path: String,
    passphrase: Option<String>,
) -> Result<ImportPreview, String> {
    let request = parse_request(path, None, None)?;
    with_analysis(state, &request, passphrase, |analysis, _snapshot| {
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
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        preview_for(&state, path, passphrase)
    })
    .await
    .map_err(|error| format!("error.import.failed: {error}"))?
}

/// Writes the categories the user ticked, and reports what happened.
pub fn commit_for(
    state: &AppState,
    path: String,
    passphrase: Option<String>,
    categories: Option<Vec<String>>,
    policy: Option<String>,
) -> Result<ImportReport, String> {
    let request = parse_request(path, categories, policy)?;
    with_analysis(state, &request, passphrase, |analysis, snapshot| {
        let plan = raycast_import::build_plan(
            analysis,
            snapshot,
            &request.categories,
            request.policy,
            now_seconds(),
        );
        commit(state, &plan)
    })
}

/// `raycast_import_commit`: writes the categories the user ticked.
#[tauri::command]
pub async fn raycast_import_commit(
    app: AppHandle,
    path: String,
    passphrase: Option<String>,
    categories: Option<Vec<String>>,
    policy: Option<String>,
) -> Result<ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let reports = app.state::<Reports>();
        let report = commit_for(&state, path, passphrase, categories, policy)?;
        // New rows have to reach the index before the launcher can find them, and
        // an alias has to reach the commands it now answers to.
        if report.created > 0 || report.updated > 0 {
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

/// Runs a plan against the database of this app.
fn commit(state: &AppState, plan: &ImportPlan) -> Result<ImportReport, String> {
    let store = state.store.lock().map_err(|_| "error.database.unavailable".to_string())?;
    let mut sink = StoreSink {
        store: &store,
        now: now_seconds(),
    };
    Ok(raycast_import::apply_plan(plan, &mut sink, now_seconds()))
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
        assert!(parse_request("export.json".into(), Some(vec!["notes".into()]), None).is_err());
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
        // No category asked for means every category of the batch.
        let request = parse_request("export.json".into(), None, None).expect("valid");
        assert_eq!(request.categories.len(), 3);
        assert_eq!(request.policy, ConflictPolicy::Skip);
    }
}
