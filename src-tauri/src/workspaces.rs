use std::sync::{atomic::Ordering, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use flickdash_core::store::Store;
use flickdash_core::window_layout::{screen_of, Rect, Screen};
use flickdash_core::workspace::{
    self, Placement, WindowIdentity, Workspace, WorkspaceDisplay, WorkspaceWindow, MAX_NAME_CHARS,
    MAX_WINDOWS, MAX_WORKSPACES,
};
use flickdash_core::{fuzzy, fuzzy::Sensitivity};
use flickdash_platform::window_ops::{
    self, DesktopWindow, DisplayGeometry, WindowOpError, WindowRect,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::state::AppState;
use crate::window_bridge::{map_window_op_error, ERR_NO_SCREENS};

const STORE_KEY: &str = "desktop.workspace_snapshots";
const ERR_INVALID_NAME: &str = "error.workspace.invalid_name";
const ERR_NAME_EXISTS: &str = "error.workspace.name_exists";
const ERR_NOT_FOUND: &str = "error.workspace.not_found";
const ERR_EMPTY: &str = "error.workspace.empty";
const ERR_LIMIT: &str = "error.workspace.limit";
const ERR_STORAGE: &str = "error.workspace.storage";
const ERR_TARGET_UNAVAILABLE: &str = "error.window.target_unavailable";

// Serialize requests that read and mutate the multi-window arrangement.
static WORKSPACE_OPERATION: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowSearchView {
    id: String,
    title: String,
    app_name: String,
    minimized: bool,
    screen_id: Option<u32>,
    screen_index: Option<u32>,
    screen_primary: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceView {
    id: String,
    name: String,
    window_count: usize,
}

impl From<&Workspace> for WorkspaceView {
    fn from(workspace: &Workspace) -> Self {
        Self {
            id: workspace.id.clone(),
            name: workspace.name.clone(),
            window_count: workspace.windows.len(),
        }
    }
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceRestoreView {
    matched: usize,
    missing: usize,
    failed: usize,
    applied: usize,
}

fn identity(window: &DesktopWindow) -> WindowIdentity {
    WindowIdentity {
        live_id: window.live_id(),
        app_key: window.app_key.clone(),
        title: window.window.title.clone(),
    }
}

fn available_windows() -> Result<Vec<DesktopWindow>, String> {
    window_ops::list_desktop_windows().map_err(map_window_op_error)
}

fn workspace_windows() -> Result<Vec<DesktopWindow>, String> {
    Ok(available_windows()?
        .into_iter()
        .filter(|window| !window.window.minimized)
        .collect())
}

fn search_windows(
    windows: Vec<DesktopWindow>,
    query: &str,
    sensitivity: Sensitivity,
    screens: &[Screen],
) -> Vec<WindowSearchView> {
    let query = fuzzy::prepare_query(query.trim());
    let mut results: Vec<_> = windows
        .into_iter()
        .filter_map(|window| {
            let score = workspace::window_search_score(
                &query,
                &window.app_name,
                &window.window.title,
                sensitivity,
            )?;
            let screen = screen_of(
                screens,
                &crate::window_bridge::to_core_rect(window.window.bounds),
            );
            Some((
                score,
                WindowSearchView {
                    id: window.live_id(),
                    title: window.window.title,
                    app_name: window.app_name,
                    minimized: window.window.minimized,
                    screen_id: screen.map(|index| screens[index].id),
                    screen_index: screen.map(|index| index as u32 + 1),
                    screen_primary: screen
                        .map(|index| screens[index].is_primary)
                        .unwrap_or(false),
                },
            ))
        })
        .collect();
    results.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    results.into_iter().map(|(_, window)| window).collect()
}

#[tauri::command]
pub async fn window_search(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<WindowSearchView>, String> {
    let sensitivity = *state
        .sensitivity
        .read()
        .map_err(|_| ERR_TARGET_UNAVAILABLE)?;
    let screens = Displays::of(&app)?.screens;
    tauri::async_runtime::spawn_blocking(move || {
        Ok(search_windows(
            available_windows()?,
            &query,
            sensitivity,
            &screens,
        ))
    })
    .await
    .map_err(|_| ERR_TARGET_UNAVAILABLE)?
}

#[tauri::command]
pub async fn window_activate(app: AppHandle, id: String) -> Result<(), String> {
    let action_app = app.clone();
    let generation = app
        .state::<AppState>()
        .show_generation
        .load(Ordering::Acquire);
    tauri::async_runtime::spawn_blocking(move || {
        let target = available_windows()?
            .into_iter()
            .find(|window| window.live_id() == id)
            .ok_or(ERR_TARGET_UNAVAILABLE)?;
        if action_app
            .state::<AppState>()
            .show_generation
            .load(Ordering::Acquire)
            != generation
        {
            return Err(ERR_TARGET_UNAVAILABLE.to_owned());
        }
        window_ops::activate_desktop_window(&target).map_err(|error| match error {
            WindowOpError::Unsupported => ERR_TARGET_UNAVAILABLE.to_owned(),
            error => map_window_op_error(error),
        })
    })
    .await
    .map_err(|_| ERR_TARGET_UNAVAILABLE)??;
    let hide_app = app.clone();
    app.run_on_main_thread(move || {
        if hide_app
            .state::<AppState>()
            .show_generation
            .load(Ordering::Acquire)
            == generation
        {
            crate::hide_window(&hide_app, false, true);
        }
    })
    .map_err(|_| ERR_TARGET_UNAVAILABLE.to_owned())
}

#[tauri::command]
pub async fn window_minimize(id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = available_windows()?
            .into_iter()
            .find(|window| window.live_id() == id)
            .ok_or(ERR_TARGET_UNAVAILABLE)?;
        window_ops::minimize_desktop_window(&target).map_err(|error| match error {
            WindowOpError::Unsupported => ERR_TARGET_UNAVAILABLE.to_owned(),
            error => map_window_op_error(error),
        })
    })
    .await
    .map_err(|_| ERR_TARGET_UNAVAILABLE)?
}

fn window_move_plan(
    window: &DesktopWindow,
    screen_id: u32,
    displays: &Displays,
) -> Result<(WindowRect, DisplayGeometry), WindowOpError> {
    let source_index = screen_of(&displays.screens, &to_rect(window.window.bounds))
        .ok_or(WindowOpError::EmptyRect)?;
    let target_index = displays
        .screens
        .iter()
        .position(|screen| screen.id == screen_id)
        .ok_or(WindowOpError::EmptyRect)?;
    let source = displays
        .displayed
        .get(source_index)
        .ok_or(WindowOpError::EmptyRect)?;
    let target = displays
        .displayed
        .get(target_index)
        .ok_or(WindowOpError::EmptyRect)?;
    let source = display_geometry(source);
    let target = display_geometry(target);
    let rect = window_ops::scale_between_displays(&window.window.bounds, &source, &target)?;
    Ok((rect, target))
}

#[tauri::command]
pub async fn window_move(app: AppHandle, id: String, screen_id: u32) -> Result<(), String> {
    let displays = Displays::of(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let target = available_windows()?
            .into_iter()
            .find(|window| window.live_id() == id)
            .ok_or(ERR_TARGET_UNAVAILABLE)?;
        let (rect, display) =
            window_move_plan(&target, screen_id, &displays).map_err(map_window_op_error)?;
        window_ops::set_desktop_window_bounds(&target, &rect, &display).map_err(|error| match error
        {
            WindowOpError::Unsupported => ERR_TARGET_UNAVAILABLE.to_owned(),
            error => map_window_op_error(error),
        })
    })
    .await
    .map_err(|_| ERR_TARGET_UNAVAILABLE)?
}

pub(crate) fn load_workspaces(store: &Store) -> Result<Vec<Workspace>, String> {
    match store.get_setting(STORE_KEY).map_err(|_| ERR_STORAGE)? {
        Some(value) => serde_json::from_str(&value).map_err(|_| ERR_STORAGE.to_owned()),
        None => Ok(Vec::new()),
    }
}

pub(crate) fn write_workspaces(store: &Store, workspaces: &[Workspace]) -> Result<(), String> {
    let value = serde_json::to_string(workspaces).map_err(|_| ERR_STORAGE)?;
    store
        .set_setting(STORE_KEY, &value)
        .map_err(|_| ERR_STORAGE.to_owned())
}

fn validate_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(ERR_INVALID_NAME.to_owned());
    }
    Ok(name)
}

fn new_workspace(
    store: &Store,
    name: String,
    windows: Vec<WorkspaceWindow>,
) -> Result<WorkspaceView, String> {
    let mut workspaces = load_workspaces(store)?;
    if windows.is_empty() {
        return Err(ERR_EMPTY.to_owned());
    }
    if workspaces.len() >= MAX_WORKSPACES || windows.len() > MAX_WINDOWS {
        return Err(ERR_LIMIT.to_owned());
    }
    let name = validate_name(&name)?.to_owned();
    let name_key = name.to_lowercase();
    if workspaces
        .iter()
        .any(|workspace| workspace.name.to_lowercase() == name_key)
    {
        return Err(ERR_NAME_EXISTS.to_owned());
    }
    let mut id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ERR_STORAGE)?
        .as_nanos();
    while workspaces
        .iter()
        .any(|workspace| workspace.id == format!("{id:x}"))
    {
        id += 1;
    }
    let workspace = Workspace {
        id: format!("{id:x}"),
        name,
        windows,
    };
    let view = WorkspaceView::from(&workspace);
    workspaces.push(workspace);
    write_workspaces(store, &workspaces)?;
    Ok(view)
}

#[tauri::command]
pub fn workspace_list(state: State<'_, AppState>) -> Result<Vec<WorkspaceView>, String> {
    let store = state.store.lock().map_err(|_| ERR_STORAGE)?;
    let workspaces = load_workspaces(&store)?;
    Ok(workspaces.iter().rev().map(WorkspaceView::from).collect())
}

fn to_rect(bounds: WindowRect) -> Rect {
    Rect::new(
        bounds.x,
        bounds.y,
        i32::try_from(bounds.width).unwrap_or(i32::MAX),
        i32::try_from(bounds.height).unwrap_or(i32::MAX),
    )
}

fn to_window_rect(rect: Rect) -> WindowRect {
    WindowRect::new(
        rect.x,
        rect.y,
        rect.width.max(0) as u32,
        rect.height.max(0) as u32,
    )
}

struct Displays {
    screens: Vec<Screen>,
    displayed: Vec<WorkspaceDisplay>,
}

impl Displays {
    fn of(app: &AppHandle) -> Result<Self, String> {
        let mut screens = Vec::new();
        let mut displayed = Vec::new();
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
        for monitor in app.available_monitors().map_err(|_| ERR_NO_SCREENS)? {
            // AppKit window geometry is in points; Win32 operates in pixels.
            let scale = monitor.scale_factor();
            if !scale.is_finite() || scale <= 0.0 {
                continue;
            }
            let divisor = if cfg!(target_os = "macos") {
                scale
            } else {
                1.0
            };
            let native = |value: f64| (value / divisor).round() as i32;
            let frame = Rect::new(
                native(f64::from(monitor.position().x)),
                native(f64::from(monitor.position().y)),
                native(f64::from(monitor.size().width)),
                native(f64::from(monitor.size().height)),
            );
            if frame.is_empty() {
                continue;
            }
            let work = monitor.work_area();
            let area = Rect::new(
                native(f64::from(work.position.x)),
                native(f64::from(work.position.y)),
                native(f64::from(work.size.width)),
                native(f64::from(work.size.height)),
            );
            let bounds = if area.is_empty() { frame } else { area };
            let id = monitor.name().cloned().unwrap_or_default();
            let native_scale = if cfg!(target_os = "macos") {
                1.0
            } else {
                scale
            };
            displayed.push(WorkspaceDisplay {
                id,
                bounds,
                scale: native_scale,
            });
            let is_primary = match (&primary_name, primary_pos) {
                (Some(name), _) => monitor.name() == Some(name),
                (None, Some(position)) => monitor.position() == &position,
                (None, None) => screens.is_empty(),
            };
            screens.push(Screen::new(
                screens.len() as u32 + 1,
                frame,
                bounds,
                native_scale,
                is_primary,
            ));
        }
        if displayed.is_empty() {
            return Err(ERR_NO_SCREENS.to_owned());
        }
        Ok(Self { screens, displayed })
    }

    fn containing(&self, rect: Rect) -> Option<&WorkspaceDisplay> {
        self.displayed.get(screen_of(&self.screens, &rect)?)
    }

    fn restore_target(
        &self,
        saved: &WorkspaceWindow,
        current: &DesktopWindow,
    ) -> Result<(WindowRect, DisplayGeometry), WindowOpError> {
        let mut same_screen = self
            .displayed
            .iter()
            .filter(|candidate| !saved.display.id.is_empty() && candidate.id == saved.display.id);
        let destination = match (same_screen.next(), same_screen.next()) {
            (Some(display), None) => Some(display),
            _ => self.containing(to_rect(current.window.bounds)),
        }
        .ok_or(WindowOpError::EmptyRect)?;
        if saved.placement == Placement::Relative {
            let rect = saved.relative_target(destination.bounds);
            if rect.is_empty() {
                return Err(WindowOpError::EmptyRect);
            }
            return Ok((to_window_rect(rect), display_geometry(destination)));
        }
        let source = display_geometry(&saved.display);
        let destination = display_geometry(destination);
        let rect =
            window_ops::scale_between_displays(&to_window_rect(saved.rect), &source, &destination)?;
        Ok((rect, destination))
    }
}

/// Screen geometry in the coordinate space used by native window operations.
pub(crate) fn native_screens(app: &AppHandle) -> Result<Vec<Screen>, String> {
    Ok(Displays::of(app)?.screens)
}

fn display_geometry(display: &WorkspaceDisplay) -> DisplayGeometry {
    DisplayGeometry::new(
        display.id.clone(),
        to_window_rect(display.bounds),
        display.scale,
    )
}

#[tauri::command]
pub async fn workspace_save(app: AppHandle, name: String) -> Result<WorkspaceView, String> {
    validate_name(&name)?;
    let displays = Displays::of(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = WORKSPACE_OPERATION.lock().map_err(|_| ERR_STORAGE)?;
        let windows = workspace_windows()?
            .into_iter()
            .filter_map(|window| {
                let rect = to_rect(window.window.bounds);
                let display = displays.containing(rect)?.clone();
                (!rect.is_empty()).then(|| WorkspaceWindow {
                    placement: Placement::Snapshot,
                    identity: identity(&window),
                    rect,
                    display,
                })
            })
            .collect();
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| ERR_STORAGE)?;
        new_workspace(&store, name, windows)
    })
    .await
    .map_err(|_| ERR_STORAGE)?
}

fn restore_windows(
    saved: &Workspace,
    windows: &[DesktopWindow],
    displays: &Displays,
    dry_run: bool,
    mut apply: impl FnMut(&DesktopWindow, &WindowRect, &DisplayGeometry) -> Result<(), WindowOpError>,
) -> WorkspaceRestoreView {
    let current_ids: Vec<_> = windows.iter().map(identity).collect();
    let plan = workspace::match_workspace(&saved.windows, &current_ids);
    let mut summary = WorkspaceRestoreView::default();
    for (entry, index) in saved.windows.iter().zip(plan) {
        let Some(index) = index else {
            summary.missing += 1;
            continue;
        };
        summary.matched += 1;
        let window = &windows[index];
        let Ok((target, display)) = displays.restore_target(entry, window) else {
            summary.failed += 1;
            continue;
        };
        if dry_run {
            continue;
        }
        match apply(window, &target, &display) {
            Ok(()) => summary.applied += 1,
            Err(_) => summary.failed += 1,
        }
    }
    summary
}

#[tauri::command]
pub async fn workspace_restore(
    app: AppHandle,
    id: String,
    dry_run: bool,
) -> Result<WorkspaceRestoreView, String> {
    let displays = Displays::of(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = WORKSPACE_OPERATION.lock().map_err(|_| ERR_STORAGE)?;
        let saved = {
            let state = app.state::<AppState>();
            let store = state.store.lock().map_err(|_| ERR_STORAGE)?;
            load_workspaces(&store)?
                .into_iter()
                .find(|workspace| workspace.id == id)
                .ok_or(ERR_NOT_FOUND)?
        };
        let windows = workspace_windows()?;
        Ok(restore_windows(
            &saved,
            &windows,
            &displays,
            dry_run,
            window_ops::set_desktop_window_bounds,
        ))
    })
    .await
    .map_err(|_| ERR_STORAGE)?
}

#[tauri::command]
pub async fn workspace_remove(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _operation = WORKSPACE_OPERATION.lock().map_err(|_| ERR_STORAGE)?;
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| ERR_STORAGE)?;
        let mut workspaces = load_workspaces(&store)?;
        let index = workspaces
            .iter()
            .position(|workspace| workspace.id == id)
            .ok_or(ERR_NOT_FOUND)?;
        workspaces.remove(index);
        write_workspaces(&store, &workspaces)
    })
    .await
    .map_err(|_| ERR_STORAGE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_platform::window_ops::NativeWindowInfo;

    fn display(id: &str, x: i32, scale: f64) -> WorkspaceDisplay {
        WorkspaceDisplay {
            id: id.to_owned(),
            bounds: Rect::new(x, 0, 800, 600),
            scale,
        }
    }

    fn window(id: u64, title: &str, x: i32) -> DesktopWindow {
        DesktopWindow {
            window: NativeWindowInfo {
                id,
                pid: 2,
                title: title.to_owned(),
                bounds: WindowRect::new(x, 25, 300, 200),
                minimized: false,
            },
            app_key: "test.editor".to_owned(),
            app_name: "Editor".to_owned(),
            process_start: 10,
        }
    }

    fn saved_window(window: &DesktopWindow) -> WorkspaceWindow {
        WorkspaceWindow {
            placement: Placement::Snapshot,
            identity: identity(window),
            rect: to_rect(window.window.bounds),
            display: display("left", -800, 1.0),
        }
    }

    #[test]
    fn search_uses_title_app_and_the_exact_live_id() {
        let before = window(1, "Budget", 0);
        let after = window(2, "Budget", 0);
        let different = window(3, "Other", 0);
        let found = search_windows(
            vec![before.clone(), after.clone(), different],
            "Editor Budget",
            Sensitivity::Medium,
            &[],
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, before.live_id());
        assert_eq!(found[1].id, after.live_id());
        assert_ne!(found[0].id, found[1].id);
    }

    #[test]
    fn search_reports_the_screen_a_window_sits_on() {
        let screens = vec![
            Screen::new(
                1,
                Rect::new(0, 0, 1000, 800),
                Rect::new(0, 0, 1000, 800),
                1.0,
                true,
            ),
            Screen::new(
                2,
                Rect::new(1000, 0, 1000, 800),
                Rect::new(1000, 0, 1000, 800),
                1.0,
                false,
            ),
        ];
        let found = search_windows(
            vec![window(1, "Budget", 1200)],
            "Budget",
            Sensitivity::Medium,
            &screens,
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].screen_id, Some(2));
        assert_eq!(found[0].screen_index, Some(2));
        assert!(!found[0].screen_primary);

        let without_screens = search_windows(
            vec![window(1, "Budget", 1200)],
            "Budget",
            Sensitivity::Medium,
            &[],
        );
        assert_eq!(without_screens[0].screen_id, None);
        assert_eq!(without_screens[0].screen_index, None);
        assert!(!without_screens[0].screen_primary);
    }

    #[test]
    fn save_round_trips_and_never_overwrites_existing_names() {
        let store = Store::open_in_memory().unwrap();
        let snapshot = saved_window(&window(1, "Project", -750));
        let saved = new_workspace(&store, " Work ".to_owned(), vec![snapshot.clone()]).unwrap();
        assert_eq!(saved.name, "Work");
        assert_eq!(
            load_workspaces(&store).unwrap()[0].windows,
            std::slice::from_ref(&snapshot)
        );
        assert_eq!(
            new_workspace(&store, "work".to_owned(), vec![snapshot]).unwrap_err(),
            ERR_NAME_EXISTS
        );
        assert_eq!(load_workspaces(&store).unwrap().len(), 1);
    }

    #[test]
    fn preview_never_moves_windows_and_restore_falls_back_to_current_monitor() {
        let a = window(1, "Project", -750);
        let b = window(2, "Closed", -300);
        let saved = Workspace {
            id: "work".into(),
            name: "Work".into(),
            windows: vec![saved_window(&a), saved_window(&b)],
        };
        let surviving = window(1, "Project", 250);
        let right = display("right", 0, 1.0);
        let displays = Displays {
            screens: vec![Screen::without_insets(1, right.bounds, 1.0, true)],
            displayed: vec![right],
        };
        let preview = restore_windows(
            &saved,
            std::slice::from_ref(&surviving),
            &displays,
            true,
            |_, _, _| panic!("dry run must not move a window"),
        );
        assert_eq!(
            (
                preview.matched,
                preview.missing,
                preview.applied,
                preview.failed
            ),
            (1, 1, 0, 0)
        );
        let mut observed = Vec::new();
        let applied = restore_windows(&saved, &[surviving], &displays, false, |window, rect, _| {
            observed.push((window.window.id, *rect));
            Ok(())
        });
        assert_eq!(observed, [(1, WindowRect::new(50, 25, 300, 200))]);
        assert_eq!(
            (
                applied.matched,
                applied.missing,
                applied.applied,
                applied.failed
            ),
            (1, 1, 1, 0)
        );
    }

    #[test]
    fn imported_relative_layout_restores_only_a_unique_open_app() {
        use flickdash_core::raycast_import::{analyze, ExistingData, ImportOperation};
        let source = br#"{"windowLayouts":[{"name":"Desk","windows":[
              {"appId":"test.editor","rect":{"x":0.5,"y":0,"width":0.5,"height":1}}
        ]}]}"#;
        let a = analyze("fixture.json", source, &ExistingData::new(), 42).unwrap();
        let Some(ImportOperation::SaveLayout(saved)) = &a.candidates[0].operation else {
            panic!("missing workspace");
        };
        let display = display("right", 800, 2.0);
        let screens = Displays {
            screens: vec![Screen::without_insets(1, display.bounds, 2.0, true)],
            displayed: vec![display],
        };
        let open = [window(1, "First", 820), window(2, "Second", 1000)];
        let ambiguous =
            restore_windows(saved, &open, &screens, false, |_, _, _| panic!("ambiguous"));
        assert_eq!(ambiguous.missing, 1);
        let preview = restore_windows(saved, &open[..1], &screens, true, |_, _, _| {
            panic!("preview")
        });
        assert_eq!((preview.matched, preview.applied), (1, 0));
        let result = restore_windows(saved, &open[..1], &screens, false, |win, rect, _| {
            assert_eq!(win.window.id, 1);
            assert_eq!(*rect, WindowRect::new(1200, 0, 400, 600));
            Ok(())
        });
        assert_eq!(result.applied, 1);
    }

    #[test]
    fn moving_to_another_display_preserves_relative_position_and_scales_dpi() {
        let window = DesktopWindow {
            window: NativeWindowInfo {
                id: 7,
                pid: 2,
                title: "Project".into(),
                bounds: WindowRect::new(100, 100, 400, 300),
                minimized: false,
            },
            app_key: "editor".into(),
            app_name: "Editor".into(),
            process_start: 10,
        };
        let displays = Displays {
            screens: vec![
                Screen::new(
                    1,
                    Rect::new(0, 0, 1440, 900),
                    Rect::new(0, 0, 1440, 900),
                    2.0,
                    true,
                ),
                Screen::new(
                    2,
                    Rect::new(1440, 0, 1920, 1080),
                    Rect::new(1440, 0, 1920, 1080),
                    1.0,
                    false,
                ),
            ],
            displayed: vec![
                WorkspaceDisplay {
                    id: "builtin".into(),
                    bounds: Rect::new(0, 0, 1440, 900),
                    scale: 2.0,
                },
                WorkspaceDisplay {
                    id: "external".into(),
                    bounds: Rect::new(1440, 0, 1920, 1080),
                    scale: 1.0,
                },
            ],
        };
        let (rect, target) = window_move_plan(&window, 2, &displays).unwrap();
        assert_eq!(rect, WindowRect::new(1490, 50, 200, 150));
        assert_eq!(target.bounds, WindowRect::new(1440, 0, 1920, 1080));
        assert!(matches!(
            window_move_plan(&window, 99, &displays),
            Err(WindowOpError::EmptyRect)
        ));
    }
}
