use super::*;

#[tauri::command]
pub fn window_layout_commands() -> Vec<crate::window_bridge::WindowCommandDescriptor> {
    crate::window_bridge::list_window_layout_commands()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowScreenView {
    pub id: u32,
    pub name: String,
    pub frame: flickdash_core::window_layout::Rect,
    pub work_area: flickdash_core::window_layout::Rect,
    pub scale_factor: f64,
    pub is_primary: bool,
}

fn collect_screen_views(app: &AppHandle) -> Vec<WindowScreenView> {
    let primary_name = app
        .primary_monitor()
        .ok()
        .flatten()
        .and_then(|monitor| monitor.name().cloned());
    let primary_pos = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| *monitor.position());
    let monitors = app.available_monitors().unwrap_or_default();
    monitors
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let scale = monitor.scale_factor();
            let safe_scale = if scale.is_finite() && scale > 0.0 {
                scale
            } else {
                1.0
            };
            let pos = monitor.position();
            let size = monitor.size();
            let work = monitor.work_area();
            let frame = flickdash_core::window_layout::Rect::new(
                (f64::from(pos.x) / safe_scale).round() as i32,
                (f64::from(pos.y) / safe_scale).round() as i32,
                (f64::from(size.width) / safe_scale).round() as i32,
                (f64::from(size.height) / safe_scale).round() as i32,
            );
            let work_area = flickdash_core::window_layout::Rect::new(
                (f64::from(work.position.x) / safe_scale).round() as i32,
                (f64::from(work.position.y) / safe_scale).round() as i32,
                (f64::from(work.size.width) / safe_scale).round() as i32,
                (f64::from(work.size.height) / safe_scale).round() as i32,
            );
            let name = monitor
                .name()
                .cloned()
                .unwrap_or_else(|| format!("Display {}", index + 1));
            let is_primary = match (&primary_name, primary_pos) {
                (Some(p_name), _) => monitor.name() == Some(p_name),
                (None, Some(p_pos)) => *pos == p_pos,
                (None, None) => index == 0,
            };
            WindowScreenView {
                id: (index + 1) as u32,
                name,
                frame,
                work_area,
                scale_factor: safe_scale,
                is_primary,
            }
        })
        .collect()
}

pub(crate) fn collect_screens(app: &AppHandle) -> Vec<flickdash_core::window_layout::Screen> {
    collect_screen_views(app)
        .into_iter()
        .map(|view| {
            flickdash_core::window_layout::Screen::new(
                view.id,
                view.frame,
                view.work_area,
                view.scale_factor,
                view.is_primary,
            )
        })
        .collect()
}

#[tauri::command]
pub fn window_layout_screens(app: AppHandle) -> Vec<WindowScreenView> {
    collect_screen_views(&app)
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowRectInput {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLayoutResultView {
    pub applied: bool,
    pub dry_run: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub(super) fn window_gap_insets(state: &AppState) -> flickdash_core::window_layout::Insets {
    let gap = state
        .store
        .lock()
        .ok()
        .and_then(|store| {
            store
                .get_setting(crate::state::WINDOW_GAP_SETTING)
                .ok()
                .flatten()
        })
        .and_then(|raw| raw.parse::<i32>().ok())
        .filter(|value| matches!(value, 0 | 4 | 8 | 12 | 16))
        .unwrap_or(0);
    flickdash_core::window_layout::Insets::new(gap, gap, gap, gap)
}

pub(super) fn push_window_rect(
    state: &AppState,
    window_id: u64,
    rect: flickdash_platform::window_ops::WindowRect,
) {
    if let Ok(mut guard) = state.last_window_rects.lock() {
        let stack = guard.entry(window_id).or_default();
        if stack.last().copied() == Some(rect) {
            return;
        }
        stack.push(rect);
        if stack.len() > crate::state::MAX_WINDOW_RESTORE_HISTORY {
            let overflow = stack.len() - crate::state::MAX_WINDOW_RESTORE_HISTORY;
            stack.drain(0..overflow);
        }
    }
}

pub(super) fn peek_window_rect(
    state: &AppState,
    window_id: u64,
) -> Option<flickdash_platform::window_ops::WindowRect> {
    state.last_window_rects.lock().ok().and_then(|guard| {
        guard
            .get(&window_id)
            .and_then(|stack| stack.last().copied())
    })
}

pub(super) fn pop_window_rect(state: &AppState, window_id: u64) {
    if let Ok(mut guard) = state.last_window_rects.lock() {
        if let Some(stack) = guard.get_mut(&window_id) {
            stack.pop();
            if stack.is_empty() {
                guard.remove(&window_id);
            }
        }
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn window_layout_apply(
    app: AppHandle,
    command_id: String,
    current_rect: WindowRectInput,
    previous_rect: Option<WindowRectInput>,
    screens: Vec<flickdash_core::window_layout::Screen>,
    insets: Option<flickdash_core::window_layout::Insets>,
    dry_run: Option<bool>,
) -> Result<WindowLayoutResultView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let generation = state
            .show_generation
            .load(std::sync::atomic::Ordering::SeqCst);
        let current = flickdash_platform::window_ops::WindowRect::new(
            current_rect.x,
            current_rect.y,
            current_rect.width,
            current_rect.height,
        );
        let previous = previous_rect
            .map(|rect| {
                flickdash_platform::window_ops::WindowRect::new(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                )
            })
            .or_else(|| {
                if dry_run != Some(false) || command_id != "window.restore" {
                    return None;
                }
                let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
                let windows = flickdash_platform::window_ops::list_windows(true).ok()?;
                let win = crate::window_bridge::pick_target_window(
                    &windows,
                    target_pid,
                    std::process::id(),
                )?;
                peek_window_rect(&state, win.id)
            });
        let insets = insets.unwrap_or_else(|| window_gap_insets(&state));
        let result = if dry_run == Some(false) {
            let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
            let native_screens = crate::workspaces::native_screens(&app)?;
            let (window_id, original, op_result) =
                crate::window_bridge::apply_active_layout_command_for_target(
                    &native_screens,
                    &command_id,
                    target_pid,
                    std::process::id(),
                    previous,
                    insets,
                )?;
            if command_id == "window.restore" {
                pop_window_rect(&state, window_id);
            } else {
                push_window_rect(&state, window_id, original);
            }
            hide_after_work(&app, generation, true, true)?;
            op_result
        } else {
            let resolved_screens = if screens.is_empty() {
                collect_screens(&app)
            } else {
                screens
            };
            crate::window_bridge::plan_layout_command(
                flickdash_platform::window_ops::window_ops_enabled(dry_run),
                &resolved_screens,
                current,
                &command_id,
                previous,
                insets,
            )?
        };
        Ok(WindowLayoutResultView {
            applied: result.applied,
            dry_run: result.dry_run,
            x: result.target.x,
            y: result.target.y,
            width: result.target.width,
            height: result.target.height,
        })
    })
    .await
    .map_err(|_| crate::window_bridge::ERR_UNSUPPORTED.to_string())?
}

#[tauri::command]
pub async fn window_open_accessibility_settings() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(target_os = "macos")]
        {
            let status = std::process::Command::new("open")
                .arg(
                    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                )
                .status()
                .map_err(|_| crate::window_bridge::ERR_UNSUPPORTED.to_string())?;
            if status.success() {
                Ok(())
            } else {
                Err(crate::window_bridge::ERR_UNSUPPORTED.to_string())
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(crate::window_bridge::ERR_UNSUPPORTED.to_string())
        }
    })
    .await
    .map_err(|_| crate::window_bridge::ERR_UNSUPPORTED.to_string())?
}

pub(super) fn apply_builtin(app: &AppHandle, state: &AppState, action: &str) -> Result<(), String> {
    flickdash_core::window_layout::LayoutCommand::parse(action)
        .ok_or_else(|| format!("{}: {action}", crate::window_bridge::ERR_UNKNOWN_COMMAND))?;
    let screens = crate::workspaces::native_screens(app)?;
    let target_pid = state.previous_pid.lock().ok().and_then(|guard| *guard);
    let insets = window_gap_insets(state);
    let previous_rect = if action == "window.restore" {
        let windows = flickdash_platform::window_ops::list_windows(true).ok();
        windows
            .as_deref()
            .and_then(|list| {
                crate::window_bridge::pick_target_window(list, target_pid, std::process::id())
            })
            .and_then(|win| peek_window_rect(state, win.id))
    } else {
        None
    };
    let (window_id, original, _result) =
        crate::window_bridge::apply_active_layout_command_for_target(
            &screens,
            action,
            target_pid,
            std::process::id(),
            previous_rect,
            insets,
        )?;
    if action == "window.restore" {
        pop_window_rect(state, window_id);
    } else {
        push_window_rect(state, window_id, original);
    }
    Ok(())
}
