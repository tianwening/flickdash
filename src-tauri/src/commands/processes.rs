use super::*;

#[tauri::command]
pub async fn process_list() -> Result<Vec<ProcessRow>, String> {
    // The list is polled while the process monitor is open; collecting it
    // spawns `ps` / `tasklist` and reads kernel counters, so it runs on the
    // blocking pool instead of stalling the window thread every poll.
    tauri::async_runtime::spawn_blocking(|| {
        flickdash_platform::processes::list_processes()
            .map(|rows| {
                rows.into_iter()
                    .map(|row| ProcessRow {
                        pid: row.pid,
                        name: row.name,
                        cpu_percent: row.cpu_percent,
                        cpu_value: row.cpu_value,
                        memory: row.memory,
                        memory_kb: row.memory_kb,
                        start_time: row.start_time,
                        icon_path: row.icon_path,
                    })
                    .collect()
            })
            .map_err(|error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.process.unsupported: {detail}")
                }
                other => format!("error.process.list_failed: {other}"),
            })
    })
    .await
    .map_err(|_| "error.process.list_failed".to_string())?
}

#[tauri::command]
pub async fn process_kill(pid: u32, force: bool, start_time: Option<u64>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        flickdash_platform::processes::kill_process_checked(pid, force, start_time).map_err(
            |error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.process.unsupported: {detail}")
                }
                flickdash_platform::PlatformError::ApplicationNotRunning(_) => {
                    "error.process.target_unavailable".to_string()
                }
                other => format!("error.process.kill_failed: {other}"),
            },
        )
    })
    .await
    .map_err(|_| "error.process.kill_failed".to_string())?
}

/// Returns a data URL for the icon of the application behind a process.
///
/// Processes share icons by application bundle, so requests are keyed by
/// their path and reuse the bounded icon cache and extraction limiter.
/// Extraction runs on the blocking pool; the window thread stays free.
#[tauri::command]
pub async fn process_icon(
    state: State<'_, AppState>,
    path: String,
) -> Result<Option<String>, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return Ok(None);
    }
    let key = format!("process:{trimmed}");
    let icon_path = trimmed.to_string();
    let mut retried = false;
    loop {
        if let Some(cached) = state.icon_cache.get(&key) {
            return Ok(cached);
        }
        let generation = state.icon_cache.generation();
        if let Some(waiter) = state.icon_cache.subscribe(&key) {
            let icon = tauri::async_runtime::spawn_blocking(move || waiter.recv().unwrap_or(None))
                .await
                .unwrap_or(None);
            if icon.is_some() || state.icon_cache.generation() == generation {
                return Ok(icon);
            }
            if retried {
                return Ok(state.icon_cache.get(&key).unwrap_or(None));
            }
            retried = true;
            continue;
        }
        let limiter = state.icon_limiter.clone();
        let extraction_path = icon_path.clone();
        let bytes = tauri::async_runtime::spawn_blocking(move || {
            let _slot = limiter.acquire();
            flickdash_platform::application_icon(&extraction_path)
        })
        .await
        .ok()
        .flatten();
        let icon = bytes.map(|bytes| {
            const PREFIX: &str = "data:image/png;base64,";
            use base64::Engine;
            format!(
                "{PREFIX}{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            )
        });
        state.icon_cache.store_at(&key, generation, icon.clone());
        return Ok(icon);
    }
}

/// A snapshot of the machine: CPU, memory and disk usage.
#[tauri::command]
pub async fn system_metrics() -> Result<SystemMetricsView, String> {
    // Polled every two seconds by the monitor page; the kernel calls and the
    // disk statfs stay off the window thread.
    tauri::async_runtime::spawn_blocking(|| {
        let metrics = flickdash_platform::metrics::sample().map_err(|error| match error {
            flickdash_platform::PlatformError::Unsupported(detail) => {
                format!("error.metrics.unsupported: {detail}")
            }
            other => format!("error.metrics.sample_failed: {other}"),
        })?;
        Ok(SystemMetricsView {
            cpu_percent: metrics.cpu_percent,
            cpu_user_percent: metrics.cpu_user_percent,
            cpu_system_percent: metrics.cpu_system_percent,
            cpu_cores: metrics.cpu_cores,
            memory_used: format_kb(metrics.memory_used_kb),
            memory_total: format_kb(metrics.memory_total_kb),
            memory_percent: flickdash_platform::metrics::memory_percent(
                metrics.memory_used_kb,
                metrics.memory_total_kb,
            ),
            disk_used: format_kb(metrics.disk_used_kb),
            disk_total: format_kb(metrics.disk_total_kb),
            disk_percent: flickdash_platform::metrics::disk_percent(
                metrics.disk_used_kb,
                metrics.disk_total_kb,
            ),
        })
    })
    .await
    .map_err(|_| "error.metrics.sample_failed".to_string())?
}

/// Formats a size in kilobytes the way the process list does.
fn format_kb(kb: u64) -> String {
    if kb >= 1024 * 1024 {
        format!("{:.1} GB", kb as f64 / (1024.0 * 1024.0))
    } else if kb >= 1024 {
        format!("{:.0} MB", kb as f64 / 1024.0)
    } else {
        format!("{kb} KB")
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRow {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: String,
    pub cpu_value: f64,
    pub memory: String,
    pub memory_kb: u64,
    pub start_time: Option<u64>,
    pub icon_path: Option<String>,
}

/// The applications that can be uninstalled.
#[tauri::command]
pub async fn uninstall_list() -> Result<Vec<UninstallRow>, String> {
    // Enumerating application bundles reads and parses every Info.plist.
    tauri::async_runtime::spawn_blocking(|| {
        flickdash_platform::uninstall::list_applications()
            .map(|entries| {
                entries
                    .into_iter()
                    .map(|entry| UninstallRow {
                        id: entry.id,
                        name: entry.name,
                        version: entry.version,
                        location: entry.location,
                    })
                    .collect()
            })
            .map_err(|error| match error {
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.uninstall.unsupported: {detail}")
                }
                other => format!("error.uninstall.list_failed: {other}"),
            })
    })
    .await
    .map_err(|_| "error.uninstall.list_failed".to_string())?
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    /// False means the platform only handed off to its uninstaller so far.
    pub verified: bool,
}

/// Removes an application by its id.
#[tauri::command]
pub async fn uninstall_run(id: String) -> Result<UninstallResult, String> {
    let outcome =
        tauri::async_runtime::spawn_blocking(move || flickdash_platform::uninstall::uninstall(&id))
            .await
            .map_err(|_| "error.uninstall.failed".to_string())?
            .map_err(|error| match error {
                flickdash_platform::PlatformError::ApplicationStillRunning(detail) => {
                    format!("error.uninstall.running: {detail}")
                }
                flickdash_platform::PlatformError::Unsupported(detail) => {
                    format!("error.uninstall.unsupported: {detail}")
                }
                flickdash_platform::PlatformError::OpenFailed(_) => {
                    "error.uninstall.ambiguous".into()
                }
                other => format!("error.uninstall.failed: {other}"),
            })?;
    Ok(UninstallResult {
        verified: outcome.verified,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetricsView {
    pub cpu_percent: f32,
    pub cpu_user_percent: f32,
    pub cpu_system_percent: f32,
    pub cpu_cores: u32,
    pub memory_used: String,
    pub memory_total: String,
    pub memory_percent: f32,
    pub disk_used: String,
    pub disk_total: String,
    pub disk_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallRow {
    pub id: String,
    pub name: String,
    pub version: String,
    pub location: String,
}
