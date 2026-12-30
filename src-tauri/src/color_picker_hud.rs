//! Picker-specific presentation built on the generic overlay scene.

use flickdash_core::color_picker::{
    format_color, ColorFormat, ColorGrid, CopyState, PickerState, RECENT_COLOR_LIMIT,
};
use flickdash_platform::screen_overlay::{FontWeight, Rect, Rgb, Scene, TextAlignment};

use crate::color_picker_protocol::NativeStrings;

const WIDTH: i32 = 372;

const PANEL: Rgb = Rgb(23, 25, 30);
const SUNKEN: Rgb = Rgb(31, 35, 42);
const CHIP: Rgb = Rgb(47, 52, 62);
const TEXT: Rgb = Rgb(247, 247, 249);
const MUTED: Rgb = Rgb(161, 168, 180);
const SUCCESS: Rgb = Rgb(44, 102, 76);
const BUSY: Rgb = Rgb(105, 77, 35);
const FROZEN: Rgb = Rgb(50, 82, 125);

pub fn build(state: &PickerState, grid: &ColorGrid, strings: &NativeStrings) -> Option<Scene> {
    let reading = state.reading()?;
    let color = state.selected_color().unwrap_or(reading.color);
    let has_recent = !state.recent().is_empty();
    let hint_top = if has_recent { 258 } else { 226 };
    let hint_step = 23;
    let height = hint_top + 3 * hint_step + 19 + 15;
    let mut scene = Scene::new(WIDTH, height);
    scene.fill(Rect::new(0, 0, WIDTH, height), 18, PANEL);

    scene.fill(Rect::new(16, 16, 104, 104), 12, SUNKEN);
    scene.pixels(
        Rect::new(18, 18, 90, 90),
        grid.width,
        grid.height,
        6,
        grid.pixels
            .iter()
            .map(|pixel| Rgb(pixel.r, pixel.g, pixel.b))
            .collect(),
        Some((grid.hotspot_x, grid.hotspot_y)),
    );

    scene.fill(Rect::new(130, 18, 72, 72), 13, SUNKEN);
    scene.fill(
        Rect::new(134, 22, 64, 64),
        9,
        Rgb(color.r, color.g, color.b),
    );
    scene.fill(Rect::new(130, 98, 64, 24), 8, CHIP);
    scene.text(
        Rect::new(130, 98, 64, 24),
        state.format().label(),
        12,
        FontWeight::Strong,
        TEXT,
        true,
        TextAlignment::Center,
    );

    if let Some((label, color)) = status(state.copy_state(), strings) {
        scene.fill(Rect::new(260, 18, 94, 28), 9, color);
        scene.text(
            Rect::new(260, 18, 94, 28),
            label,
            12,
            FontWeight::Strong,
            TEXT,
            false,
            TextAlignment::Center,
        );
    }
    if state.frozen() {
        scene.fill(Rect::new(260, 52, 94, 24), 8, FROZEN);
        scene.text(
            Rect::new(260, 52, 94, 24),
            &strings.frozen,
            11,
            FontWeight::Strong,
            TEXT,
            false,
            TextAlignment::Center,
        );
    }

    scene.text(
        Rect::new(18, 128, 336, 36),
        format_color(color, state.format()),
        25,
        FontWeight::Strong,
        TEXT,
        true,
        TextAlignment::Left,
    );

    let secondary: Vec<_> = ColorFormat::ALL
        .into_iter()
        .filter(|format| *format != state.format())
        .collect();
    for (row, format) in secondary.into_iter().enumerate() {
        let y = 168 + row as i32 * 26;
        scene.text(
            Rect::new(18, y, 48, 22),
            format.label(),
            11,
            FontWeight::Medium,
            MUTED,
            true,
            TextAlignment::Left,
        );
        scene.text(
            Rect::new(68, y, 286, 22),
            format_color(color, format),
            13,
            FontWeight::Regular,
            TEXT,
            true,
            TextAlignment::Left,
        );
    }

    if has_recent {
        scene.text(
            Rect::new(18, 224, 48, 24),
            &strings.recent,
            11,
            FontWeight::Medium,
            MUTED,
            false,
            TextAlignment::Left,
        );
        let mut x = 72;
        for (index, recent) in state.recent().iter().take(RECENT_COLOR_LIMIT).enumerate() {
            if x + 30 > WIDTH - 18 {
                break;
            }
            if state.history_index() == Some(index) {
                scene.fill(Rect::new(x - 2, 222, 34, 28), 8, TEXT);
            }
            scene.fill(
                Rect::new(x, 224, 30, 24),
                6,
                Rgb(recent.r, recent.g, recent.b),
            );
            x += 34;
        }
    }

    let hint = Rgb(153, 160, 172);
    hint_row(
        &mut scene,
        hint_top,
        &[
            Hint::Key(&strings.left_click),
            Hint::Key("C"),
            Hint::Key("Enter"),
            Hint::Label(&strings.copy),
            Hint::Key("1"),
            Hint::Key("2"),
            Hint::Key("3"),
            Hint::Label(&strings.format),
        ],
        hint,
    );
    hint_row(
        &mut scene,
        hint_top + hint_step,
        &[
            Hint::Key(&strings.right_click),
            Hint::Key("Esc"),
            Hint::Label(&strings.cancel),
        ],
        hint,
    );
    hint_row(
        &mut scene,
        hint_top + hint_step * 2,
        &[
            Hint::Key("↑"),
            Hint::Key("←"),
            Hint::Key("↓"),
            Hint::Key("→"),
            Hint::Label(&strings.move_pixel),
        ],
        hint,
    );
    let freeze_label = if state.frozen() {
        strings.unfreeze.as_str()
    } else {
        strings.freeze.as_str()
    };
    hint_row(
        &mut scene,
        hint_top + hint_step * 3,
        &[
            Hint::Key("Shift"),
            Hint::Label(&strings.cycle_format),
            Hint::Key("Space"),
            Hint::Label(freeze_label),
            Hint::Key("Tab"),
            Hint::Label(&strings.recent),
        ],
        hint,
    );
    Some(scene)
}

fn status(state: CopyState, strings: &NativeStrings) -> Option<(&str, Rgb)> {
    match state {
        CopyState::Selecting => None,
        CopyState::Committing => Some((strings.copying.as_str(), BUSY)),
        CopyState::Copied => Some((strings.copied.as_str(), SUCCESS)),
    }
}

enum Hint<'a> {
    Key(&'a str),
    Label(&'a str),
}

fn approximate_width(text: &str, size: i32) -> i32 {
    text.chars()
        .map(|character| {
            if character.is_ascii() {
                (size as f32 * 0.56).ceil() as i32
            } else {
                size
            }
        })
        .sum()
}

fn hint_row(scene: &mut Scene, y: i32, items: &[Hint<'_>], label_color: Rgb) {
    let mut x = 18;
    for item in items {
        match item {
            Hint::Key(label) => {
                let width = (approximate_width(label, 10) + 14).max(22);
                if x + width > WIDTH - 16 {
                    break;
                }
                scene.fill(Rect::new(x, y, width, 19), 5, CHIP);
                scene.text(
                    Rect::new(x, y, width, 19),
                    *label,
                    10,
                    FontWeight::Medium,
                    TEXT,
                    true,
                    TextAlignment::Center,
                );
                x += width + 5;
            }
            Hint::Label(label) => {
                let width = approximate_width(label, 11).max(8);
                if x + width > WIDTH - 16 {
                    break;
                }
                scene.text(
                    Rect::new(x, y, width + 2, 19),
                    *label,
                    11,
                    FontWeight::Regular,
                    label_color,
                    false,
                    TextAlignment::Left,
                );
                x += width + 10;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flickdash_core::color_picker::{
        PickerGesture, PickerOutcome, PickerReading, PixelPoint, Rgb8,
    };
    use flickdash_platform::screen_overlay::SceneItem;

    fn strings() -> NativeStrings {
        NativeStrings {
            copy: "Copy".to_string(),
            cancel: "Cancel".to_string(),
            copied: "Copied".to_string(),
            copying: "Copying".to_string(),
            left_click: "Left click".to_string(),
            right_click: "Right click".to_string(),
            cycle_format: "Cycle format".to_string(),
            format: "Format".to_string(),
            move_pixel: "Move 1 px".to_string(),
            freeze: "Freeze".to_string(),
            unfreeze: "Unfreeze".to_string(),
            frozen: "Frozen".to_string(),
            recent: "Recent".to_string(),
        }
    }

    #[test]
    fn the_hud_contains_the_active_color_and_copy_state() {
        let mut state = PickerState::new(ColorFormat::Hex);
        state.update_reading(PickerReading {
            color: Rgb8::new(18, 52, 86),
            coordinate: PixelPoint { x: 12, y: 34 },
        });
        let rgba = [18, 52, 86, 255];
        let grid = ColorGrid::from_rgba(1, 1, &rgba, 0, 0).unwrap();
        let scene = build(&state, &grid, &strings()).unwrap();
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "#123456"
        )));
        assert!(!scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "X 0012   Y 0034"
        )));
        assert!(!scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if matches!(text.as_str(), "W" | "A" | "S" | "D")
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "↑"
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "Freeze"
        )));
        for label in [
            "Copy",
            "Format",
            "Cancel",
            "Move 1 px",
            "Cycle format",
            "Freeze",
            "Recent",
        ] {
            assert!(
                scene
                    .items
                    .iter()
                    .any(|item| matches!(item, SceneItem::Text { text, .. } if text == label)),
                "missing hint label: {label}"
            );
        }
        assert!(scene.height <= 330);
    }

    #[test]
    fn frozen_state_and_recent_preview_are_rendered() {
        let mut state = PickerState::new(ColorFormat::Hex)
            .with_recent([Rgb8::new(0xAA, 0xBB, 0xCC), Rgb8::new(0x11, 0x22, 0x33)]);
        state.update_reading(PickerReading {
            color: Rgb8::new(1, 2, 3),
            coordinate: PixelPoint { x: 5, y: 6 },
        });
        assert_eq!(
            state.apply(PickerGesture::ToggleFreeze),
            PickerOutcome::Freeze(true)
        );
        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(Some(0))
        );
        let rgba = [1, 2, 3, 255];
        let grid = ColorGrid::from_rgba(1, 1, &rgba, 0, 0).unwrap();
        let scene = build(&state, &grid, &strings()).unwrap();
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "#AABBCC"
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "Frozen"
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Text { text, .. } if text == "Unfreeze"
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Fill { color, .. } if *color == Rgb(0xAA, 0xBB, 0xCC)
        )));
        assert!(scene.items.iter().any(|item| matches!(
            item,
            SceneItem::Fill { rect, color, .. }
                if *color == TEXT && rect.x == 70 && rect.y == 222 && rect.width == 34
        )));
        assert!(scene.height <= 365);
    }
}
