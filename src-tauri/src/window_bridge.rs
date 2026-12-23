use flickdash_core::window_layout::{self, Insets, LayoutCommand, Rect, Screen};
use flickdash_platform::window_ops::WindowRect;
use serde::{Deserialize, Serialize};

/// Descriptor exposed to the frontend and plugin runtime `WindowManagement` API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowCommandDescriptor {
    /// The stable command id. The front end owns the display text.
    pub id: String,
}

/// Host-layer conversion between core layout geometry and platform window geometry.
/// Keeps `flickdash-platform` independent from `flickdash-core` so Windows target
/// Clippy stays green offline.
#[allow(dead_code)]
pub fn to_window_rect(rect: Rect) -> WindowRect {
    WindowRect {
        x: rect.x,
        y: rect.y,
        width: rect.width.max(0) as u32,
        height: rect.height.max(0) as u32,
    }
}

#[allow(dead_code)]
pub fn to_core_rect(rect: WindowRect) -> Rect {
    Rect {
        x: rect.x,
        y: rect.y,
        width: i32::try_from(rect.width).unwrap_or(i32::MAX),
        height: i32::try_from(rect.height).unwrap_or(i32::MAX),
    }
}

/// Lists all window layout commands available for hotkey binding and plugin API calls.
#[allow(dead_code)]
pub fn list_window_layout_commands() -> Vec<WindowCommandDescriptor> {
    LayoutCommand::all()
        .into_iter()
        .map(|command| WindowCommandDescriptor {
            id: command.as_str().to_string(),
        })
        .collect()
}

/// Computes the target platform `WindowRect` for a typed `LayoutCommand`.
#[allow(dead_code)]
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
#[allow(dead_code)]
pub fn apply_layout_command_id(
    screens: &[Screen],
    current_rect: WindowRect,
    command_id: &str,
    previous_rect: Option<WindowRect>,
    insets: Insets,
) -> Result<WindowRect, String> {
    let command = LayoutCommand::parse(command_id)
        .ok_or_else(|| format!("unknown window layout command: {command_id}"))?;
    if command == LayoutCommand::Restore {
        return Ok(previous_rect.unwrap_or(current_rect));
    }
    Ok(compute_layout(screens, current_rect, command, insets))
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
        .is_err());
    }

    #[test]
    fn lists_all_commands_with_titles() {
        let commands = list_window_layout_commands();
        assert_eq!(commands.len(), window_layout::HOTKEY_COMMAND_IDS.len());
        assert!(commands.iter().all(|cmd| !cmd.id.is_empty()));
    }
}
