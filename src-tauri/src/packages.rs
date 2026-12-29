//! The package manager view of the panel.
//!
//! The panel reads the package managers of the machine and shows what can be
//! upgraded and what is broken. Upgrades run in a Rust-managed background queue
//! serialized per provider so hiding the launcher never interrupts an active
//! upgrade. Explicit terminal execution remains available as a fallback.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use flickdash_packages::{
    mark_duplicates, select_providers, PackageKind, PackageRow, PackageState, Provider,
};
use flickdash_platform::packages::{self, PackageAction};

use crate::state::{AppState, PACKAGES_PROVIDER_SETTING};

/// Maximum number of recent tasks retained for UI sync.
const MAX_RETAINED_TASKS: usize = 20;
/// Minimum interval between streaming task progress events.
const STREAM_EMIT_INTERVAL: Duration = Duration::from_millis(150);

/// Localized notification templates provided by the front end.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageNotifyTemplates {
    pub failed_title: String,
    pub failed_body: String,
    pub interactive_body: String,
    pub batch_done_title: String,
    pub batch_done_body: String,
    pub batch_partial_body: String,
}

/// Public snapshot of a single background package task.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageTaskView {
    pub task_id: u64,
    pub provider: String,
    pub action: String,
    pub id: String,
    pub name: String,
    pub kind: String,
    pub package_state: String,
    pub status: String,
    pub last_line: String,
    pub tail_lines: Vec<String>,
    pub error: Option<String>,
    pub needs_terminal: bool,
}

#[derive(Clone)]
struct QueuedPackageTask {
    task_id: u64,
    provider: Provider,
    action: PackageAction,
    name: String,
    cancel: Arc<AtomicBool>,
    notify: PackageNotifyTemplates,
    is_upgrade_all: bool,
}

#[derive(Default)]
struct BatchTracker {
    succeeded: usize,
    failed: usize,
    has_upgrade_all: bool,
    notify: Option<PackageNotifyTemplates>,
}

impl BatchTracker {
    fn total(&self) -> usize {
        self.succeeded + self.failed
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Default)]
struct PackageTaskInner {
    next_id: u64,
    tasks: Vec<PackageTaskView>,
    queues: HashMap<String, VecDeque<QueuedPackageTask>>,
    active_providers: HashSet<String>,
    cancel_flags: HashMap<u64, Arc<AtomicBool>>,
    batch: BatchTracker,
}

/// Managed backend state for background package updates.
#[derive(Clone, Default)]
pub struct PackageTaskState {
    inner: Arc<Mutex<PackageTaskInner>>,
}

impl PackageTaskState {
    /// Signals every active background package process to terminate on app exit.
    pub fn shutdown(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.queues.clear();
            for flag in inner.cancel_flags.values() {
                flag.store(true, Ordering::Relaxed);
            }
        }
    }
}
/// What one package manager of the machine looks like.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageProviderView {
    /// The stable id of the provider.
    pub id: String,
    /// Whether the command of the provider was found.
    pub installed: bool,
    /// The version of the provider, empty when it prints none.
    pub version: String,
    /// The stable error code when the provider could not be read.
    pub error: Option<String>,
    /// How many packages can be upgraded.
    pub upgradable: usize,
    /// How many packages are broken.
    pub broken: usize,
}

/// One package of one provider.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageRowView {
    /// The manager that owns the package.
    pub provider: String,
    /// What kind of package it is.
    pub kind: String,
    /// The identity the owning manager knows it by.
    pub id: String,
    /// The name to show.
    pub name: String,
    /// The installed version.
    pub installed_version: String,
    /// The version that is available.
    pub available_version: String,
    /// Why the package is in the list.
    pub state: String,
    /// Whether another provider seems to own a package of the same name.
    pub duplicate: bool,
}

/// The packages of the machine.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageSnapshotView {
    /// Every package manager, installed or not.
    pub providers: Vec<PackageProviderView>,
    /// The packages that can be upgraded and the ones that are broken.
    pub rows: Vec<PackageRowView>,
    /// The space a cleanup would free.
    pub cleanup_bytes: u64,
    /// The provider the view is locked to, or `auto`.
    pub selection: String,
}

/// The provider the view is locked to.
fn selection_of(state: &AppState) -> String {
    state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting(PACKAGES_PROVIDER_SETTING).ok().flatten())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "auto".to_string())
}

/// The stable error code of a failure of a package manager.
fn error_code(error: &flickdash_platform::PlatformError) -> String {
    use flickdash_platform::PlatformError;
    match error {
        PlatformError::Unsupported(_) => "error.packages.unsupported".to_string(),
        PlatformError::LaunchFailed(detail) if detail.contains("timed out") => {
            "error.packages.timeout".to_string()
        }
        PlatformError::LaunchFailed(_) => "error.packages.not_found".to_string(),
        PlatformError::OpenFailed(_) => "error.packages.terminal_failed".to_string(),
        PlatformError::ApplicationNotRunning(_) => "error.packages.not_found".to_string(),
        PlatformError::ApplicationStillRunning(_) => "error.packages.failed".to_string(),
        PlatformError::AutomationDenied => "error.system.automation_denied".to_string(),
        PlatformError::Io(_) => "error.packages.failed".to_string(),
    }
}

/// Reads every package manager of the machine.
fn build_snapshot(selection: &str) -> PackageSnapshotView {
    let statuses = packages::detect_providers();
    let available: Vec<Provider> = statuses
        .iter()
        .filter(|status| status.installed)
        .map(|status| status.provider)
        .collect();
    let chosen = select_providers(selection, &available);

    let mut rows: Vec<PackageRow> = Vec::new();
    let mut cleanup_bytes = 0u64;
    let mut failures: Vec<(Provider, String)> = Vec::new();
    for provider in &chosen {
        match packages::collect(*provider) {
            Ok(snapshot) => {
                rows.extend(snapshot.rows);
                cleanup_bytes += snapshot.cleanup_bytes;
            }
            Err(error) => failures.push((*provider, error_code(&error))),
        }
    }
    // The duplicates are marked over all providers at once: a package that
    // two managers know is only a duplicate when both are on screen.
    mark_duplicates(&mut rows);
    rows.sort_by(|left, right| {
        let rank = |provider: Provider| {
            Provider::ALL
                .iter()
                .position(|candidate| *candidate == provider)
                .unwrap_or(usize::MAX)
        };
        let state = |value: PackageState| match value {
            PackageState::Upgradable => 0,
            PackageState::Broken => 1,
        };
        rank(left.provider)
            .cmp(&rank(right.provider))
            .then_with(|| state(left.state).cmp(&state(right.state)))
            .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
    });

    let providers = statuses
        .iter()
        .map(|status| {
            let own = || rows.iter().filter(|row| row.provider == status.provider);
            PackageProviderView {
                id: status.provider.as_str().to_string(),
                installed: status.installed,
                version: status.version.clone(),
                error: failures
                    .iter()
                    .find(|(provider, _)| *provider == status.provider)
                    .map(|(_, code)| code.clone()),
                upgradable: own()
                    .filter(|row| row.state == PackageState::Upgradable)
                    .count(),
                broken: own()
                    .filter(|row| row.state == PackageState::Broken)
                    .count(),
            }
        })
        .collect();

    let rows = rows
        .into_iter()
        .map(|row| PackageRowView {
            provider: row.provider.as_str().to_string(),
            kind: match row.kind {
                PackageKind::Formula => "formula".to_string(),
                PackageKind::Cask => "cask".to_string(),
                PackageKind::Program => "program".to_string(),
            },
            id: row.id,
            name: row.name,
            installed_version: row.installed_version,
            available_version: row.available_version,
            state: match row.state {
                PackageState::Upgradable => "upgradable".to_string(),
                PackageState::Broken => "broken".to_string(),
            },
            duplicate: row.duplicate,
        })
        .collect();

    PackageSnapshotView {
        providers,
        rows,
        cleanup_bytes,
        selection: selection.to_string(),
    }
}

/// Reads the package managers of the machine.
#[tauri::command]
pub async fn packages_snapshot(state: State<'_, AppState>) -> Result<PackageSnapshotView, String> {
    let selection = selection_of(&state);
    tauri::async_runtime::spawn_blocking(move || build_snapshot(&selection))
        .await
        .map_err(|error| format!("error.packages.failed: {error}"))
}

/// The package managers of the machine, without reading their packages.
#[tauri::command]
pub async fn packages_providers() -> Result<Vec<PackageProviderView>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        packages::detect_providers()
            .into_iter()
            .map(|status| PackageProviderView {
                id: status.provider.as_str().to_string(),
                installed: status.installed,
                version: status.version,
                error: None,
                upgradable: 0,
                broken: 0,
            })
            .collect::<Vec<PackageProviderView>>()
    })
    .await
    .map_err(|error| format!("error.packages.failed: {error}"))
}

/// The kind of a package, as the panel sends it.
fn kind_of(value: Option<&str>) -> PackageKind {
    match value {
        Some("cask") => PackageKind::Cask,
        Some("program") => PackageKind::Program,
        _ => PackageKind::Formula,
    }
}

/// The state of a package, as the panel sends it.
fn package_state_of(value: Option<&str>) -> PackageState {
    match value {
        Some("broken") => PackageState::Broken,
        _ => PackageState::Upgradable,
    }
}

/// Carries out a change of a package manager in a terminal window.
#[tauri::command]
pub async fn packages_action(
    action: String,
    provider: String,
    id: Option<String>,
    kind: Option<String>,
    package_state: Option<String>,
) -> Result<(), String> {
    let Some(provider) = Provider::parse(&provider) else {
        return Err("error.packages.unknown_provider".to_string());
    };
    let action = match action.as_str() {
        "upgrade" => PackageAction::Upgrade {
            id: id.unwrap_or_default(),
            kind: kind_of(kind.as_deref()),
            state: package_state_of(package_state.as_deref()),
        },
        "upgradeAll" => PackageAction::UpgradeAll,
        "diagnostics" => PackageAction::Diagnostics,
        _ => return Err("error.packages.unknown_action".to_string()),
    };
    tauri::async_runtime::spawn_blocking(move || packages::run_action(provider, action))
        .await
        .map_err(|error| format!("error.packages.failed: {error}"))?
        .map_err(|error| error_code(&error))
}

fn snapshot_tasks(state: &PackageTaskState) -> Vec<PackageTaskView> {
    state
        .inner
        .lock()
        .map(|inner| inner.tasks.clone())
        .unwrap_or_default()
}

fn emit_tasks(app: &AppHandle, state: &PackageTaskState) {
    let _ = app.emit("packages://tasks", snapshot_tasks(state));
}

fn format_template(template: &str, name: &str) -> String {
    template.replace("{name}", name)
}

fn trim_retained(tasks: &mut Vec<PackageTaskView>) {
    while tasks.len() > MAX_RETAINED_TASKS {
        if let Some(index) = tasks
            .iter()
            .position(|task| task.status != "queued" && task.status != "running")
        {
            tasks.remove(index);
        } else {
            break;
        }
    }
}

fn maybe_send_batch_notification(inner: &mut PackageTaskInner) {
    let still_busy =
        !inner.active_providers.is_empty() || inner.queues.values().any(|queue| !queue.is_empty());
    if still_busy {
        return;
    }
    let total = inner.batch.total();
    if total == 0 {
        inner.batch.reset();
        return;
    }
    let should_notify = total > 1 || (inner.batch.has_upgrade_all && inner.batch.failed == 0);
    if should_notify {
        if let Some(copy) = &inner.batch.notify {
            if !copy.batch_done_title.is_empty() {
                let body = if inner.batch.failed == 0 {
                    copy.batch_done_body
                        .replace("{count}", &inner.batch.succeeded.to_string())
                } else {
                    copy.batch_partial_body
                        .replace("{ok}", &inner.batch.succeeded.to_string())
                        .replace("{failed}", &inner.batch.failed.to_string())
                };
                if !body.is_empty() {
                    packages::send_system_notification(&copy.batch_done_title, &body);
                }
            }
        }
    }
    inner.batch.reset();
}

fn spawn_provider_worker(app: AppHandle, state: PackageTaskState, provider_key: String) {
    std::thread::spawn(move || loop {
        let next_job = {
            let Ok(mut inner) = state.inner.lock() else {
                return;
            };
            let job = inner
                .queues
                .get_mut(&provider_key)
                .and_then(VecDeque::pop_front);
            if let Some(ref queued) = job {
                if let Some(task) = inner
                    .tasks
                    .iter_mut()
                    .find(|item| item.task_id == queued.task_id)
                {
                    task.status = "running".to_string();
                }
                job
            } else {
                inner.active_providers.remove(&provider_key);
                maybe_send_batch_notification(&mut inner);
                None
            }
        };

        let Some(job) = next_job else {
            emit_tasks(&app, &state);
            break;
        };
        emit_tasks(&app, &state);

        let mut last_emit = Instant::now();
        let state_for_lines = state.clone();
        let app_for_lines = app.clone();
        let task_id = job.task_id;
        let outcome =
            packages::run_streaming(job.provider, &job.action, job.cancel.clone(), |line| {
                let should_emit = if let Ok(mut inner) = state_for_lines.inner.lock() {
                    if let Some(task) = inner.tasks.iter_mut().find(|item| item.task_id == task_id)
                    {
                        task.last_line = line.to_string();
                        if task.tail_lines.len() >= 40 {
                            task.tail_lines.remove(0);
                        }
                        task.tail_lines.push(line.to_string());
                    }
                    if last_emit.elapsed() >= STREAM_EMIT_INTERVAL {
                        last_emit = Instant::now();
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                if should_emit {
                    emit_tasks(&app_for_lines, &state_for_lines);
                }
            });

        let done_task = {
            let Ok(mut inner) = state.inner.lock() else {
                return;
            };
            inner.cancel_flags.remove(&task_id);
            let mut notify_failure: Option<(String, String)> = None;
            let mut done_view = None;
            let mut was_success = false;
            let mut was_failure = false;
            if let Some(task) = inner.tasks.iter_mut().find(|item| item.task_id == task_id) {
                match outcome {
                    Ok(result) if result.cancelled => {
                        task.status = "cancelled".to_string();
                    }
                    Ok(result) if result.success => {
                        task.status = "succeeded".to_string();
                        task.tail_lines = result.tail_lines;
                        task.error = None;
                        was_success = true;
                    }
                    Ok(result) => {
                        task.status = "failed".to_string();
                        task.tail_lines = result.tail_lines;
                        task.needs_terminal = result.needs_terminal;
                        task.error = Some(if result.needs_terminal {
                            "error.packages.needs_terminal".to_string()
                        } else {
                            "error.packages.upgrade_failed".to_string()
                        });
                        was_failure = true;
                        if !job.notify.failed_title.is_empty() {
                            let body_tpl = if result.needs_terminal
                                && !job.notify.interactive_body.is_empty()
                            {
                                &job.notify.interactive_body
                            } else {
                                &job.notify.failed_body
                            };
                            let body = format_template(body_tpl, &job.name);
                            if !body.is_empty() {
                                notify_failure = Some((job.notify.failed_title.clone(), body));
                            }
                        }
                    }
                    Err(err) => {
                        task.status = "failed".to_string();
                        task.error = Some(error_code(&err));
                        was_failure = true;
                        if !job.notify.failed_title.is_empty() {
                            let body = format_template(&job.notify.failed_body, &job.name);
                            if !body.is_empty() {
                                notify_failure = Some((job.notify.failed_title.clone(), body));
                            }
                        }
                    }
                }
                done_view = Some(task.clone());
            }
            if was_success {
                inner.batch.succeeded += 1;
            } else if was_failure {
                inner.batch.failed += 1;
            }
            if was_success || was_failure {
                if job.is_upgrade_all {
                    inner.batch.has_upgrade_all = true;
                }
                if inner.batch.notify.is_none() && !job.notify.batch_done_title.is_empty() {
                    inner.batch.notify = Some(job.notify.clone());
                }
            }
            trim_retained(&mut inner.tasks);
            if let Some((title, body)) = notify_failure {
                packages::send_system_notification(&title, &body);
            }
            done_view
        };

        emit_tasks(&app, &state);
        if let Some(task) = done_task {
            let _ = app.emit("packages://task-done", task);
        }
    });
}

/// Returns the active and recent background package tasks.
#[tauri::command]
pub fn packages_tasks(task_state: State<'_, PackageTaskState>) -> Vec<PackageTaskView> {
    snapshot_tasks(&task_state)
}

/// Queues a background package upgrade task serialized per provider.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn packages_start(
    app: AppHandle,
    task_state: State<'_, PackageTaskState>,
    action: String,
    provider: String,
    id: Option<String>,
    name: Option<String>,
    kind: Option<String>,
    package_state: Option<String>,
    notify: Option<PackageNotifyTemplates>,
) -> Result<PackageTaskView, String> {
    let Some(parsed_provider) = Provider::parse(&provider) else {
        return Err("error.packages.unknown_provider".to_string());
    };
    let id_value = id.unwrap_or_default();
    let kind_value = kind.unwrap_or_else(|| "formula".to_string());
    let state_value = package_state.unwrap_or_else(|| "upgradable".to_string());
    let display_name = name
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if id_value.is_empty() {
                provider.clone()
            } else {
                id_value.clone()
            }
        });
    let (parsed_action, is_upgrade_all) = match action.as_str() {
        "upgrade" => (
            PackageAction::Upgrade {
                id: id_value.clone(),
                kind: kind_of(Some(&kind_value)),
                state: package_state_of(Some(&state_value)),
            },
            false,
        ),
        "upgradeAll" => (PackageAction::UpgradeAll, true),
        _ => return Err("error.packages.unknown_action".to_string()),
    };

    // Validate the id/command eagerly so unsafe IDs fail before queueing.
    packages::provider_program_and_args(parsed_provider, &parsed_action)
        .map_err(|error| error_code(&error))?;

    let should_spawn;
    let created_view;
    {
        let mut inner = task_state
            .inner
            .lock()
            .map_err(|_| "error.packages.failed".to_string())?;
        if let Some(existing) = inner.tasks.iter().find(|task| {
            task.provider == provider
                && task.action == action
                && task.id == id_value
                && (task.status == "queued" || task.status == "running")
        }) {
            return Ok(existing.clone());
        }
        inner.next_id += 1;
        let task_id = inner.next_id;
        let cancel = Arc::new(AtomicBool::new(false));
        let view = PackageTaskView {
            task_id,
            provider: provider.clone(),
            action,
            id: id_value,
            name: display_name.clone(),
            kind: kind_value,
            package_state: state_value,
            status: "queued".to_string(),
            last_line: String::new(),
            tail_lines: Vec::new(),
            error: None,
            needs_terminal: false,
        };
        inner.tasks.insert(0, view.clone());
        trim_retained(&mut inner.tasks);
        inner.cancel_flags.insert(task_id, cancel.clone());
        inner
            .queues
            .entry(provider.clone())
            .or_default()
            .push_back(QueuedPackageTask {
                task_id,
                provider: parsed_provider,
                action: parsed_action,
                name: display_name,
                cancel,
                notify: notify.unwrap_or_default(),
                is_upgrade_all,
            });
        should_spawn = inner.active_providers.insert(provider.clone());
        created_view = view;
    }

    emit_tasks(&app, &task_state);
    if should_spawn {
        spawn_provider_worker(app, task_state.inner().clone(), provider);
    }
    Ok(created_view)
}

/// Cancels a queued or running background package task.
#[tauri::command]
pub fn packages_cancel(
    app: AppHandle,
    task_state: State<'_, PackageTaskState>,
    task_id: u64,
) -> Result<(), String> {
    let mut changed = false;
    {
        let mut inner = task_state
            .inner
            .lock()
            .map_err(|_| "error.packages.failed".to_string())?;
        if let Some(flag) = inner.cancel_flags.get(&task_id) {
            flag.store(true, Ordering::Relaxed);
        }
        let mut removed_from_queue = false;
        for queue in inner.queues.values_mut() {
            let before = queue.len();
            queue.retain(|job| job.task_id != task_id);
            if queue.len() != before {
                removed_from_queue = true;
            }
        }
        if removed_from_queue {
            inner.cancel_flags.remove(&task_id);
            if let Some(task) = inner.tasks.iter_mut().find(|item| item.task_id == task_id) {
                task.status = "cancelled".to_string();
                changed = true;
            }
        }
    }
    if changed {
        emit_tasks(&app, &task_state);
    }
    Ok(())
}

/// Removes a finished/failed/cancelled task from the retained task list.
#[tauri::command]
pub fn packages_dismiss_task(
    app: AppHandle,
    task_state: State<'_, PackageTaskState>,
    task_id: u64,
) -> Result<(), String> {
    {
        let mut inner = task_state
            .inner
            .lock()
            .map_err(|_| "error.packages.failed".to_string())?;
        inner.tasks.retain(|task| {
            task.task_id != task_id || task.status == "queued" || task.status == "running"
        });
    }
    emit_tasks(&app, &task_state);
    Ok(())
}
