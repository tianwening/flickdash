use flickdash_core::model::{Command, CommandKind, CommandPayload};
use flickdash_core::window_layout::{self, Insets, LayoutCommand, Rect, Screen};
use flickdash_platform::window_ops::{
    apply_window_bounds, DisplayGeometry, NativeWindowInfo, WindowOpError, WindowOpResult,
    WindowRect,
};
use serde::{Deserialize, Serialize};

pub const ERR_UNKNOWN_COMMAND: &str = "error.window.unknown_command";
pub const ERR_NO_SCREENS: &str = "error.window.no_screens";
pub const ERR_INVALID_RECT: &str = "error.window.invalid_rect";
pub const ERR_DISABLED: &str = "error.window.disabled";
pub const ERR_PERMISSION_DENIED: &str = "error.window.permission_denied";
pub const ERR_UNSUPPORTED: &str = "error.window.unsupported";
pub const ERR_INVALID_SCALE: &str = "error.window.invalid_scale";
pub const ERR_OVERFLOW: &str = "error.window.overflow";

/// Descriptor exposed to the frontend and plugin runtime `WindowManagement` API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowCommandDescriptor {
    /// The stable command id. The front end owns the display text.
    pub id: String,
    /// The i18n message key for the command title.
    pub title_key: String,
    /// The optional i18n message key for the command description.
    pub description_key: Option<String>,
}

/// Maps a `WindowOpError` from the platform layer to a stable `error.window.*` code.
pub fn map_window_op_error(error: WindowOpError) -> String {
    match error {
        WindowOpError::Disabled => ERR_DISABLED.to_string(),
        WindowOpError::InvalidScale => ERR_INVALID_SCALE.to_string(),
        WindowOpError::EmptyRect => ERR_INVALID_RECT.to_string(),
        WindowOpError::Overflow => ERR_OVERFLOW.to_string(),
        WindowOpError::PermissionDenied => ERR_PERMISSION_DENIED.to_string(),
        WindowOpError::Unsupported => ERR_UNSUPPORTED.to_string(),
    }
}

/// Returns the existing i18n keys for a layout command.
pub fn command_i18n_keys(command: LayoutCommand) -> (&'static str, Option<&'static str>) {
    match command {
        LayoutCommand::LeftHalf => ("window.action.leftHalf", Some("window.action.leftHalfDesc")),
        LayoutCommand::RightHalf => (
            "window.action.rightHalf",
            Some("window.action.rightHalfDesc"),
        ),
        LayoutCommand::TopHalf => ("window.action.topHalf", Some("window.action.topHalfDesc")),
        LayoutCommand::BottomHalf => (
            "window.action.bottomHalf",
            Some("window.action.bottomHalfDesc"),
        ),
        LayoutCommand::TopLeftQuarter => (
            "window.action.topLeftQuarter",
            Some("window.action.topLeftQuarterDesc"),
        ),
        LayoutCommand::TopRightQuarter => (
            "window.action.topRightQuarter",
            Some("window.action.topRightQuarterDesc"),
        ),
        LayoutCommand::BottomLeftQuarter => (
            "window.action.bottomLeftQuarter",
            Some("window.action.bottomLeftQuarterDesc"),
        ),
        LayoutCommand::BottomRightQuarter => (
            "window.action.bottomRightQuarter",
            Some("window.action.bottomRightQuarterDesc"),
        ),
        LayoutCommand::Maximize => ("window.action.maximize", Some("window.action.maximizeDesc")),
        LayoutCommand::AlmostMaximize => (
            "window.action.almostMaximize",
            Some("window.action.almostMaximizeDesc"),
        ),
        LayoutCommand::MaximizeHeight => (
            "window.action.maximizeHeight",
            Some("window.action.maximizeHeightDesc"),
        ),
        LayoutCommand::Larger => ("window.action.larger", Some("window.action.largerDesc")),
        LayoutCommand::Smaller => ("window.action.smaller", Some("window.action.smallerDesc")),
        LayoutCommand::Restore => ("window.action.restore", None),
        LayoutCommand::Center => ("window.action.center", Some("window.action.centerDesc")),
        LayoutCommand::LeftThird => (
            "window.action.leftThird",
            Some("window.action.leftThirdDesc"),
        ),
        LayoutCommand::CenterThird => (
            "window.action.centerThird",
            Some("window.action.centerThirdDesc"),
        ),
        LayoutCommand::RightThird => (
            "window.action.rightThird",
            Some("window.action.rightThirdDesc"),
        ),
        LayoutCommand::FirstTwoThirds => ("window.action.firstTwoThirds", None),
        LayoutCommand::LastTwoThirds => ("window.action.lastTwoThirds", None),
        LayoutCommand::NextScreen => (
            "window.action.nextScreen",
            Some("window.action.nextScreenDesc"),
        ),
        LayoutCommand::PreviousScreen => (
            "window.action.prevScreen",
            Some("window.action.prevScreenDesc"),
        ),
        LayoutCommand::MoveToScreen { .. } => ("window.action.moveToScreen", None),
    }
}

fn command_keywords(command: LayoutCommand) -> Vec<String> {
    let mut keywords = vec![
        "window".to_string(),
        "layout".to_string(),
        "窗口".to_string(),
    ];
    keywords.push(command.as_str().to_string());
    match command {
        LayoutCommand::LeftHalf => keywords.extend(["left", "half", "左半屏"].map(str::to_string)),
        LayoutCommand::RightHalf => {
            keywords.extend(["right", "half", "右半屏"].map(str::to_string))
        }
        LayoutCommand::TopHalf => keywords.extend(["top", "half", "上半屏"].map(str::to_string)),
        LayoutCommand::BottomHalf => {
            keywords.extend(["bottom", "half", "下半屏"].map(str::to_string))
        }
        LayoutCommand::TopLeftQuarter => {
            keywords.extend(["quarter", "top left", "左上"].map(str::to_string))
        }
        LayoutCommand::TopRightQuarter => {
            keywords.extend(["quarter", "top right", "右上"].map(str::to_string))
        }
        LayoutCommand::BottomLeftQuarter => {
            keywords.extend(["quarter", "bottom left", "左下"].map(str::to_string))
        }
        LayoutCommand::BottomRightQuarter => {
            keywords.extend(["quarter", "bottom right", "右下"].map(str::to_string))
        }
        LayoutCommand::Maximize => {
            keywords.extend(["maximize", "full", "最大化"].map(str::to_string))
        }
        LayoutCommand::AlmostMaximize => {
            keywords.extend(["almost", "maximize", "近似最大化", "留边最大化"].map(str::to_string))
        }
        LayoutCommand::MaximizeHeight => {
            keywords.extend(["height", "vertical", "垂直最大化", "高度最大化"].map(str::to_string))
        }
        LayoutCommand::Larger => {
            keywords.extend(["larger", "bigger", "grow", "放大"].map(str::to_string))
        }
        LayoutCommand::Smaller => {
            keywords.extend(["smaller", "shrink", "缩小"].map(str::to_string))
        }
        LayoutCommand::Restore => keywords.extend(["restore", "undo", "还原"].map(str::to_string)),
        LayoutCommand::Center => keywords.extend(["center", "居中"].map(str::to_string)),
        LayoutCommand::LeftThird => {
            keywords.extend(["third", "left", "三分之一"].map(str::to_string))
        }
        LayoutCommand::CenterThird => {
            keywords.extend(["third", "center", "中三分之一"].map(str::to_string))
        }
        LayoutCommand::RightThird => {
            keywords.extend(["third", "right", "右三分之一"].map(str::to_string))
        }
        LayoutCommand::FirstTwoThirds => {
            keywords.extend(["two thirds", "前三分之二"].map(str::to_string))
        }
        LayoutCommand::LastTwoThirds => {
            keywords.extend(["two thirds", "后三分之二"].map(str::to_string))
        }
        LayoutCommand::NextScreen => {
            keywords.extend(["next", "screen", "display", "下一屏"].map(str::to_string))
        }
        LayoutCommand::PreviousScreen => {
            keywords.extend(["previous", "screen", "display", "上一屏"].map(str::to_string))
        }
        LayoutCommand::MoveToScreen { .. } => {
            keywords.extend(["move", "screen", "display", "移到屏幕"].map(str::to_string))
        }
    }
    keywords
}

/// Builds unified `Command` entries for all window layout commands with stable `window.*` IDs.
pub fn window_layout_builtin_commands() -> Vec<Command> {
    LayoutCommand::all()
        .into_iter()
        .map(|command| {
            let id = command.as_str().to_string();
            let (title_key, desc_key) = command_i18n_keys(command);
            Command {
                id: id.clone(),
                title: title_key.to_string(),
                subtitle: desc_key.map(str::to_string),
                kind: CommandKind::Builtin,
                keywords: command_keywords(command),
                aliases: Vec::new(),
                payload: CommandPayload::Builtin { action: id },
            }
        })
        .collect()
}

/// Host-layer conversion between core layout geometry and platform window geometry.
/// Keeps `flickdash-platform` independent from `flickdash-core` so Windows target
/// Clippy stays green offline.
pub fn to_window_rect(rect: Rect) -> WindowRect {
    WindowRect {
        x: rect.x,
        y: rect.y,
        width: rect.width.max(0) as u32,
        height: rect.height.max(0) as u32,
    }
}

pub fn to_core_rect(rect: WindowRect) -> Rect {
    Rect {
        x: rect.x,
        y: rect.y,
        width: i32::try_from(rect.width).unwrap_or(i32::MAX),
        height: i32::try_from(rect.height).unwrap_or(i32::MAX),
    }
}

/// Ensures a target rectangle respects minimum dimensions while remaining inside
/// the screen's usable safe area.
#[allow(dead_code)]
pub fn clamp_min_size(
    rect: WindowRect,
    min_width: u32,
    min_height: u32,
    work_area: Rect,
) -> WindowRect {
    let max_width = work_area.width.max(1) as u32;
    let max_height = work_area.height.max(1) as u32;
    let width = rect.width.max(min_width).min(max_width);
    let height = rect.height.max(min_height).min(max_height);
    let max_x = work_area
        .right()
        .saturating_sub(width.min(i32::MAX as u32) as i32);
    let max_y = work_area
        .bottom()
        .saturating_sub(height.min(i32::MAX as u32) as i32);
    let x = rect.x.clamp(work_area.x, max_x.max(work_area.x));
    let y = rect.y.clamp(work_area.y, max_y.max(work_area.y));
    WindowRect::new(x, y, width, height)
}

/// Lists all window layout commands available for hotkey binding and plugin API calls.
pub fn list_window_layout_commands() -> Vec<WindowCommandDescriptor> {
    LayoutCommand::all()
        .into_iter()
        .map(|command| {
            let (title_key, desc_key) = command_i18n_keys(command);
            WindowCommandDescriptor {
                id: command.as_str().to_string(),
                title_key: title_key.to_string(),
                description_key: desc_key.map(str::to_string),
            }
        })
        .collect()
}

/// Computes the target platform `WindowRect` for a typed `LayoutCommand`.
pub fn compute_layout(
    screens: &[Screen],
    current_rect: WindowRect,
    command: LayoutCommand,
    insets: Insets,
) -> WindowRect {
    let core_rect = to_core_rect(current_rect);
    let target = window_layout::apply(screens, &core_rect, command, insets);
    to_window_rect(target)
}

/// Bridge entrypoint for `WindowManagement` plugin API and `commandHotkeys` dispatch.
/// Handles `window.restore` using `previous_rect` when available.
pub fn apply_layout_command_id(
    screens: &[Screen],
    current_rect: WindowRect,
    command_id: &str,
    previous_rect: Option<WindowRect>,
    insets: Insets,
) -> Result<WindowRect, String> {
    let command = LayoutCommand::parse(command_id)
        .ok_or_else(|| format!("{ERR_UNKNOWN_COMMAND}: {command_id}"))?;
    if screens.is_empty() {
        return Err(ERR_NO_SCREENS.to_string());
    }
    if current_rect.width == 0 || current_rect.height == 0 {
        return Err(ERR_INVALID_RECT.to_string());
    }
    if command == LayoutCommand::Restore {
        return Ok(previous_rect.unwrap_or(current_rect));
    }
    Ok(compute_layout(screens, current_rect, command, insets))
}

/// Computes the target rectangle and passes it through the gated platform adapter.
pub fn plan_layout_command(
    enabled: bool,
    screens: &[Screen],
    current_rect: WindowRect,
    command_id: &str,
    previous_rect: Option<WindowRect>,
    insets: Insets,
) -> Result<WindowOpResult, String> {
    let target = apply_layout_command_id(screens, current_rect, command_id, previous_rect, insets)?;
    let target_core = to_core_rect(target);
    let screen_index = window_layout::screen_of(screens, &target_core)
        .ok_or_else(|| ERR_NO_SCREENS.to_string())?;
    let screen = screens[screen_index];
    let display = DisplayGeometry::new(
        screen.id.to_string(),
        to_window_rect(screen.usable_area()),
        screen.effective_scale(),
    );
    apply_window_bounds(enabled, &target, &display).map_err(map_window_op_error)
}

/// Computes the target rectangle and applies it to the active native window.
#[allow(dead_code)]
pub fn apply_active_layout_command(
    screens: &[Screen],
    current_rect: WindowRect,
    command_id: &str,
    previous_rect: Option<WindowRect>,
    insets: Insets,
) -> Result<WindowOpResult, String> {
    let target = apply_layout_command_id(screens, current_rect, command_id, previous_rect, insets)?;
    let target_core = to_core_rect(target);
    let screen_index = window_layout::screen_of(screens, &target_core)
        .ok_or_else(|| ERR_NO_SCREENS.to_string())?;
    let screen = screens[screen_index];
    let display = DisplayGeometry::new(
        screen.id.to_string(),
        to_window_rect(screen.usable_area()),
        screen.effective_scale(),
    );
    let active = flickdash_platform::window_ops::active_window(true)
        .map_err(map_window_op_error)?
        .ok_or_else(|| ERR_NO_SCREENS.to_string())?;
    flickdash_platform::window_ops::set_window_bounds(true, active.id, &target, &display)
        .map_err(map_window_op_error)
}

/// Picks the window to move: prefer the app that was frontmost before the
/// launcher opened, falling back to the topmost window not owned by Flickdash.
pub fn pick_target_window(
    windows: &[NativeWindowInfo],
    target_pid: Option<u32>,
    own_pid: u32,
) -> Option<NativeWindowInfo> {
    if let Some(pid) = target_pid {
        if let Some(found) = windows
            .iter()
            .find(|window| window.pid == pid && window.bounds.width > 0 && window.bounds.height > 0)
        {
            return Some(found.clone());
        }
    }
    windows
        .iter()
        .find(|window| window.pid != own_pid && window.bounds.width > 0 && window.bounds.height > 0)
        .cloned()
}

fn rect_matches(a: WindowRect, b: WindowRect, tolerance: i32) -> bool {
    (a.x - b.x).abs() <= tolerance
        && (a.y - b.y).abs() <= tolerance
        && (a.width as i64 - b.width as i64).abs() <= i64::from(tolerance)
        && (a.height as i64 - b.height as i64).abs() <= i64::from(tolerance)
}

/// Rectangle-style repeat-to-cycle: pressing Left Half repeatedly cycles
/// `1/2 -> 2/3 -> 1/3 -> 1/2` (and similarly for Right Half).
pub fn resolve_cycle_command(
    screens: &[Screen],
    current: WindowRect,
    command_id: &str,
    insets: Insets,
) -> &'static str {
    let cycle: &[LayoutCommand] = match command_id {
        "window.left-half" => &[
            LayoutCommand::LeftHalf,
            LayoutCommand::FirstTwoThirds,
            LayoutCommand::LeftThird,
        ],
        "window.right-half" => &[
            LayoutCommand::RightHalf,
            LayoutCommand::LastTwoThirds,
            LayoutCommand::RightThird,
        ],
        _ => {
            return LayoutCommand::parse(command_id)
                .map(|cmd| cmd.as_str())
                .unwrap_or("window.restore")
        }
    };
    let current_core = to_core_rect(current);
    for (index, cmd) in cycle.iter().enumerate() {
        let candidate = to_window_rect(window_layout::apply(screens, &current_core, *cmd, insets));
        if rect_matches(current, candidate, 4) {
            return cycle[(index + 1) % cycle.len()].as_str();
        }
    }
    cycle[0].as_str()
}

fn split_vertical_thirds(length: i32) -> (i32, i32, i32) {
    let base = length / 3;
    let rem = length % 3;
    let first = base + i32::from(rem > 0);
    let second = base + i32::from(rem > 1);
    let third = base;
    (first.max(1), second.max(1), third.max(1))
}

/// Rectangle-style repeat-to-cycle for Top Half / Bottom Half:
/// cycles height `1/2 -> 2/3 -> 1/3 -> 1/2` within the inset work area.
pub fn resolve_vertical_cycle_target(
    screens: &[Screen],
    current: WindowRect,
    command_id: &str,
    insets: Insets,
) -> Option<WindowRect> {
    if !matches!(command_id, "window.top-half" | "window.bottom-half") {
        return None;
    }
    let current_core = to_core_rect(current);
    let screen_index = window_layout::screen_of(screens, &current_core)?;
    let area = insets.apply(screens[screen_index].usable_area());
    let half_top = area.height - area.height / 2;
    let half_bottom = (area.height / 2).max(1);
    let (first_third, second_third, third_third) = split_vertical_thirds(area.height);
    let candidates = if command_id == "window.top-half" {
        [
            Rect::new(area.x, area.y, area.width, half_top.max(1)),
            Rect::new(
                area.x,
                area.y,
                area.width,
                first_third.saturating_add(second_third),
            ),
            Rect::new(area.x, area.y, area.width, first_third),
        ]
    } else {
        [
            Rect::new(
                area.x,
                area.bottom().saturating_sub(half_bottom),
                area.width,
                half_bottom,
            ),
            Rect::new(
                area.x,
                area.y.saturating_add(first_third),
                area.width,
                second_third.saturating_add(third_third),
            ),
            Rect::new(
                area.x,
                area.bottom().saturating_sub(third_third),
                area.width,
                third_third,
            ),
        ]
    };
    let rects = candidates.map(to_window_rect);
    for (index, candidate) in rects.iter().enumerate() {
        if rect_matches(current, *candidate, 4) {
            return Some(rects[(index + 1) % rects.len()]);
        }
    }
    Some(rects[0])
}

/// Computes the target rectangle from the real target window's current bounds
/// and applies it directly. Returns `(original_bounds, op_result)` so callers
/// can persist `original_bounds` for `window.restore`.
pub fn apply_active_layout_command_for_target(
    screens: &[Screen],
    command_id: &str,
    target_pid: Option<u32>,
    own_pid: u32,
    previous_rect: Option<WindowRect>,
    insets: Insets,
) -> Result<(u64, WindowRect, WindowOpResult), String> {
    let windows =
        flickdash_platform::window_ops::list_windows(true).map_err(map_window_op_error)?;
    let active = pick_target_window(&windows, target_pid, own_pid)
        .ok_or_else(|| ERR_NO_SCREENS.to_string())?;
    let original = active.bounds;
    let effective_id = if matches!(command_id, "window.left-half" | "window.right-half") {
        resolve_cycle_command(screens, original, command_id, insets)
    } else {
        command_id
    };
    let target = if let Some(cycled) =
        resolve_vertical_cycle_target(screens, original, command_id, insets)
    {
        cycled
    } else {
        apply_layout_command_id(screens, original, effective_id, previous_rect, insets)?
    };
    let target_core = to_core_rect(target);
    let screen_index = window_layout::screen_of(screens, &target_core)
        .ok_or_else(|| ERR_NO_SCREENS.to_string())?;
    let screen = screens[screen_index];
    let display = DisplayGeometry::new(
        screen.id.to_string(),
        to_window_rect(screen.usable_area()),
        screen.effective_scale(),
    );
    eprintln!(
        "flickdash: window layout {effective_id} pid={} orig=({}, {}, {}x{}) target=({}, {}, {}x{}) area=({}, {}, {}x{})",
        active.pid,
        original.x,
        original.y,
        original.width,
        original.height,
        target.x,
        target.y,
        target.width,
        target.height,
        display.bounds.x,
        display.bounds.y,
        display.bounds.width,
        display.bounds.height
    );
    let result =
        flickdash_platform::window_ops::set_window_bounds(true, active.id, &target, &display)
            .map_err(map_window_op_error)?;
    Ok((active.id, original, result))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn single_screen() -> Vec<Screen> {
        vec![Screen::new(
            1,
            Rect::new(0, 0, 1440, 900),
            Rect::new(0, 24, 1440, 876),
            2.0,
            true,
        )]
    }

    #[test]
    fn converts_window_rects_losslessly() {
        let core = Rect {
            x: 10,
            y: 20,
            width: 800,
            height: 600,
        };
        let plat = to_window_rect(core);
        assert_eq!(to_core_rect(plat), core);
    }

    #[test]
    fn applies_layout_command_id_and_restores_previous_rect() {
        let screens = single_screen();
        let initial = WindowRect {
            x: 100,
            y: 120,
            width: 800,
            height: 500,
        };
        let left_third =
            apply_layout_command_id(&screens, initial, "window.left-third", None, Insets::zero())
                .expect("left-third succeeds");
        assert_eq!(
            left_third,
            WindowRect {
                x: 0,
                y: 24,
                width: 480,
                height: 876,
            }
        );
        let restored = apply_layout_command_id(
            &screens,
            left_third,
            "window.restore",
            Some(initial),
            Insets::zero(),
        )
        .expect("restore succeeds");
        assert_eq!(restored, initial);
        assert!(
            apply_layout_command_id(&screens, initial, "window.unknown", None, Insets::zero())
                .unwrap_err()
                .starts_with(ERR_UNKNOWN_COMMAND)
        );
        assert_eq!(
            apply_layout_command_id(&[], initial, "window.left-half", None, Insets::zero()),
            Err(ERR_NO_SCREENS.to_string())
        );
        assert_eq!(
            apply_layout_command_id(
                &screens,
                WindowRect::new(0, 0, 0, 100),
                "window.left-half",
                None,
                Insets::zero()
            ),
            Err(ERR_INVALID_RECT.to_string())
        );
    }

    #[test]
    fn lists_all_commands_with_titles() {
        let commands = list_window_layout_commands();
        assert_eq!(commands.len(), window_layout::HOTKEY_COMMAND_IDS.len());
        assert!(commands
            .iter()
            .all(|cmd| !cmd.id.is_empty() && !cmd.title_key.is_empty()));
    }

    #[test]
    fn builds_unified_builtin_commands_with_stable_ids() {
        let commands = window_layout_builtin_commands();
        assert_eq!(commands.len(), window_layout::HOTKEY_COMMAND_IDS.len());
        for cmd in &commands {
            assert!(cmd.id.starts_with("window."));
            assert_eq!(cmd.kind, CommandKind::Builtin);
            assert!(cmd.title.starts_with("window.action."));
        }
    }

    #[test]
    fn plan_respects_gate_and_maps_errors() {
        let screens = single_screen();
        let initial = WindowRect::new(100, 120, 800, 500);
        assert_eq!(
            plan_layout_command(
                false,
                &screens,
                initial,
                "window.left-half",
                None,
                Insets::zero()
            ),
            Err(ERR_DISABLED.to_string())
        );
        let planned = plan_layout_command(
            true,
            &screens,
            initial,
            "window.left-half",
            None,
            Insets::zero(),
        )
        .expect("dry-run plan succeeds");
        assert!(planned.dry_run);
        assert!(!planned.applied);
        assert_eq!(planned.target, WindowRect::new(0, 24, 720, 876));
    }

    #[test]
    fn top_and_bottom_half_cycle_through_vertical_thirds() {
        let screens = single_screen();
        let initial = WindowRect::new(100, 120, 800, 500);
        let top_half =
            resolve_vertical_cycle_target(&screens, initial, "window.top-half", Insets::zero())
                .expect("top half");
        assert_eq!(top_half, WindowRect::new(0, 24, 1440, 438));
        let top_two_thirds =
            resolve_vertical_cycle_target(&screens, top_half, "window.top-half", Insets::zero())
                .expect("top two thirds");
        assert_eq!(top_two_thirds, WindowRect::new(0, 24, 1440, 584));
        let top_third = resolve_vertical_cycle_target(
            &screens,
            top_two_thirds,
            "window.top-half",
            Insets::zero(),
        )
        .expect("top third");
        assert_eq!(top_third, WindowRect::new(0, 24, 1440, 292));
        let wrapped =
            resolve_vertical_cycle_target(&screens, top_third, "window.top-half", Insets::zero())
                .expect("wrap to top half");
        assert_eq!(wrapped, top_half);

        let bottom_half =
            resolve_vertical_cycle_target(&screens, initial, "window.bottom-half", Insets::zero())
                .expect("bottom half");
        assert_eq!(bottom_half, WindowRect::new(0, 462, 1440, 438));
        let bottom_two_thirds = resolve_vertical_cycle_target(
            &screens,
            bottom_half,
            "window.bottom-half",
            Insets::zero(),
        )
        .expect("bottom two thirds");
        assert_eq!(bottom_two_thirds, WindowRect::new(0, 316, 1440, 584));
        let bottom_third = resolve_vertical_cycle_target(
            &screens,
            bottom_two_thirds,
            "window.bottom-half",
            Insets::zero(),
        )
        .expect("bottom third");
        assert_eq!(bottom_third, WindowRect::new(0, 608, 1440, 292));
    }

    #[test]
    fn maps_window_op_errors_to_stable_codes() {
        assert_eq!(map_window_op_error(WindowOpError::Disabled), ERR_DISABLED);
        assert_eq!(
            map_window_op_error(WindowOpError::EmptyRect),
            ERR_INVALID_RECT
        );
        assert_eq!(
            map_window_op_error(WindowOpError::InvalidScale),
            ERR_INVALID_SCALE
        );
        assert_eq!(map_window_op_error(WindowOpError::Overflow), ERR_OVERFLOW);
        assert_eq!(
            map_window_op_error(WindowOpError::Unsupported),
            ERR_UNSUPPORTED
        );
    }

    #[test]
    fn clamps_min_size_inside_work_area() {
        let work_area = Rect::new(0, 24, 1440, 876);
        let clamped = clamp_min_size(WindowRect::new(1400, 850, 100, 100), 320, 240, work_area);
        assert_eq!(clamped.width, 320);
        assert_eq!(clamped.height, 240);
        assert!(clamped.x + clamped.width as i32 <= work_area.right());
        assert!(clamped.y + clamped.height as i32 <= work_area.bottom());
    }

    #[test]
    fn picks_previous_app_window_before_fallback() {
        let windows = vec![
            NativeWindowInfo {
                id: 1,
                pid: 100,
                title: "Flickdash".into(),
                bounds: WindowRect::new(100, 100, 600, 400),
                minimized: false,
            },
            NativeWindowInfo {
                id: 2,
                pid: 200,
                title: "Browser".into(),
                bounds: WindowRect::new(0, 24, 900, 700),
                minimized: false,
            },
            NativeWindowInfo {
                id: 3,
                pid: 300,
                title: "Editor".into(),
                bounds: WindowRect::new(50, 50, 1000, 800),
                minimized: false,
            },
        ];
        assert_eq!(pick_target_window(&windows, Some(300), 100).unwrap().id, 3);
        assert_eq!(pick_target_window(&windows, None, 100).unwrap().id, 2);
        assert_eq!(pick_target_window(&windows, Some(999), 100).unwrap().id, 2);
    }

    #[test]
    fn left_and_right_half_cycle_through_thirds() {
        let screens = single_screen();
        let start = WindowRect::new(100, 100, 800, 600);
        assert_eq!(
            resolve_cycle_command(&screens, start, "window.left-half", Insets::zero()),
            "window.left-half"
        );
        let half = compute_layout(&screens, start, LayoutCommand::LeftHalf, Insets::zero());
        assert_eq!(
            resolve_cycle_command(&screens, half, "window.left-half", Insets::zero()),
            "window.first-two-thirds"
        );
        let two_thirds = compute_layout(
            &screens,
            start,
            LayoutCommand::FirstTwoThirds,
            Insets::zero(),
        );
        assert_eq!(
            resolve_cycle_command(&screens, two_thirds, "window.left-half", Insets::zero()),
            "window.left-third"
        );
        let third = compute_layout(&screens, start, LayoutCommand::LeftThird, Insets::zero());
        assert_eq!(
            resolve_cycle_command(&screens, third, "window.left-half", Insets::zero()),
            "window.left-half"
        );
    }
}
