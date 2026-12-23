use flickdash_core::model::{Command, CommandKind, CommandPayload};
use flickdash_core::window_layout::{self, Insets, LayoutCommand, Rect, Screen};
use flickdash_platform::window_ops::{
    apply_window_bounds, DisplayGeometry, WindowOpError, WindowOpResult, WindowRect,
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
    let mut keywords = vec!["window".to_string(), "layout".to_string(), "窗口".to_string()];
    keywords.push(command.as_str().to_string());
    match command {
        LayoutCommand::LeftHalf => keywords.extend(["left", "half", "左半屏"].map(str::to_string)),
        LayoutCommand::RightHalf => keywords.extend(["right", "half", "右半屏"].map(str::to_string)),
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
        LayoutCommand::Maximize => keywords.extend(["maximize", "full", "最大化"].map(str::to_string)),
        LayoutCommand::Restore => keywords.extend(["restore", "undo", "还原"].map(str::to_string)),
        LayoutCommand::Center => keywords.extend(["center", "居中"].map(str::to_string)),
        LayoutCommand::LeftThird => keywords.extend(["third", "left", "三分之一"].map(str::to_string)),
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
pub fn clamp_min_size(rect: WindowRect, min_width: u32, min_height: u32, work_area: Rect) -> WindowRect {
    let max_width = work_area.width.max(1) as u32;
    let max_height = work_area.height.max(1) as u32;
    let width = rect.width.max(min_width).min(max_width);
    let height = rect.height.max(min_height).min(max_height);
    let max_x = work_area.right().saturating_sub(width.min(i32::MAX as u32) as i32);
    let max_y = work_area.bottom().saturating_sub(height.min(i32::MAX as u32) as i32);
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
        assert!(apply_layout_command_id(
            &screens,
            initial,
            "window.unknown",
            None,
            Insets::zero()
        )
        .unwrap_err()
        .starts_with(ERR_UNKNOWN_COMMAND));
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
            plan_layout_command(false, &screens, initial, "window.left-half", None, Insets::zero()),
            Err(ERR_DISABLED.to_string())
        );
        let planned =
            plan_layout_command(true, &screens, initial, "window.left-half", None, Insets::zero())
                .expect("dry-run plan succeeds");
        assert!(planned.dry_run);
        assert!(!planned.applied);
        assert_eq!(planned.target, WindowRect::new(0, 24, 720, 876));
        assert_eq!(map_window_op_error(WindowOpError::Disabled), ERR_DISABLED);
        assert_eq!(map_window_op_error(WindowOpError::EmptyRect), ERR_INVALID_RECT);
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
}
