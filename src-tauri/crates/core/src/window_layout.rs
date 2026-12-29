//! Window layout model (M2 preparation).
//!
//! Pure geometry only: the platform layer hands in the screens it found and the
//! rectangle of the window it is about to move, and gets the target rectangle
//! back. Nothing here talks to a window manager, so the rules are testable on
//! any machine.

use serde::{Deserialize, Serialize};

use flickdash_geom as geom;
use flickdash_geom::RectBounds;

/// One axis-aligned rectangle in *logical* points.
///
/// Logical points are what every modern desktop reports: on a 2x Retina display
/// a 2880x1800 pixel screen is 1440x900 points. Working in points is what makes
/// a non-integer scale (1.25, 1.5) behave — the platform layer converts once,
/// at the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Rect {
            x,
            y,
            width: width.max(0),
            height: height.max(0),
        }
    }

    pub fn right(&self) -> i32 {
        geom::right_i32(self.bounds())
    }

    pub fn bottom(&self) -> i32 {
        geom::bottom_i32(self.bounds())
    }

    /// Whether this rectangle has any area at all.
    pub fn is_empty(&self) -> bool {
        geom::is_empty_rect(self.bounds())
    }

    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        geom::contains_point(self.bounds(), x, y)
    }

    /// The overlap area with another rectangle, in squared points.
    pub fn intersection_area(&self, other: &Rect) -> i64 {
        geom::intersection_area(self.bounds(), other.bounds())
    }

    /// The centre point, rounded. Used when the window has no usable corner
    /// (it is minimised, or off-screen).
    pub fn center(&self) -> (i32, i32) {
        geom::rect_center(self.bounds())
    }

    /// The same rectangle, as the shared geometry primitive.
    fn bounds(&self) -> RectBounds {
        RectBounds {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}

/// One display, as the platform layer reports it.
///
/// The scale factor is a real number, so the type cannot be `Eq`; screens are
/// compared with `PartialEq`, which is all the geometry needs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    /// An identifier the platform layer can use to address the display again.
    pub id: u32,
    /// The whole screen, including the area under the menu bar or taskbar.
    pub frame: Rect,
    /// The usable area. A window is placed inside this, never under a dock.
    pub work_area: Rect,
    /// Pixels per logical point, for example 2.0 on Retina or 1.25 on a scaled
    /// Windows display. The geometry itself stays in points; the scale is kept
    /// so a caller can round to whole pixels.
    pub scale_factor: f64,
    /// Whether this is the display that carries the menu bar / taskbar.
    pub is_primary: bool,
}

impl Screen {
    pub fn new(id: u32, frame: Rect, work_area: Rect, scale_factor: f64, is_primary: bool) -> Self {
        Screen {
            id,
            frame,
            work_area,
            scale_factor,
            is_primary,
        }
    }

    /// A screen whose work area is the whole frame, for callers that only know
    /// the frame (or for tests).
    pub fn without_insets(id: u32, frame: Rect, scale_factor: f64, is_primary: bool) -> Self {
        Screen::new(id, frame, frame, scale_factor, is_primary)
    }

    /// The scale factor, guarded against a value the platform reported as zero
    /// or negative.
    pub fn effective_scale(&self) -> f64 {
        geom::effective_scale(self.scale_factor)
    }

    /// The area a window may use. A screen whose work area is empty (a driver
    /// that reported nothing) falls back to the frame, so a window is never
    /// told to be zero pixels big.
    pub fn usable_area(&self) -> Rect {
        if self.work_area.is_empty() {
            self.frame
        } else {
            self.work_area
        }
    }

    /// Snaps a point to whole device pixels of this screen. Without this a
    /// window on a 1.5x display can land on a half pixel and show a blurred
    /// edge.
    pub fn snap(&self, rect: Rect) -> Rect {
        let scale = self.effective_scale();
        let x = geom::snap_to_device_pixel(rect.x, scale);
        let y = geom::snap_to_device_pixel(rect.y, scale);
        let right = geom::snap_to_device_pixel(rect.right(), scale).max(x + 1);
        let bottom = geom::snap_to_device_pixel(rect.bottom(), scale).max(y + 1);
        Rect {
            x,
            y,
            width: right - x,
            height: bottom - y,
        }
    }
}

/// Which part of a screen a window is placed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutCommand {
    /// Fill the left half of the screen.
    LeftHalf,
    /// Fill the right half.
    RightHalf,
    /// Fill the top half.
    TopHalf,
    /// Fill the bottom half.
    BottomHalf,
    /// A quarter of the screen, named by the corner it sits in.
    TopLeftQuarter,
    TopRightQuarter,
    BottomLeftQuarter,
    BottomRightQuarter,
    /// Fill the work area.
    Maximize,
    /// Fill 90% of the work area, centered.
    AlmostMaximize,
    /// Keep horizontal position and width, fill the work area height.
    MaximizeHeight,
    /// Scale the window up by 10% around its center, clamped to the work area.
    Larger,
    /// Scale the window down by 10% around its center.
    Smaller,
    /// Restore the window to its previous frame before tiling/maximizing.
    Restore,
    /// Keep the size, put the centre on the centre of the screen.
    Center,
    /// Fill the left third of the screen.
    LeftThird,
    /// Fill the center third of the screen.
    CenterThird,
    /// Fill the right third of the screen.
    RightThird,
    /// Fill the left two thirds of the screen.
    FirstTwoThirds,
    /// Fill the right two thirds of the screen.
    LastTwoThirds,
    /// Keep the size and the relative position, move to the next screen.
    NextScreen,
    /// Keep the size and the relative position, move to the previous screen.
    PreviousScreen,
    /// Move to the screen with this id. Unknown ids are ignored.
    MoveToScreen {
        id: u32,
    },
}

/// Command IDs reserved for `commandHotkeys` bindings.
pub const HOTKEY_COMMAND_IDS: &[&str] = &[
    "window.left-half",
    "window.right-half",
    "window.top-half",
    "window.bottom-half",
    "window.top-left-quarter",
    "window.top-right-quarter",
    "window.bottom-left-quarter",
    "window.bottom-right-quarter",
    "window.maximize",
    "window.almost-maximize",
    "window.maximize-height",
    "window.larger",
    "window.smaller",
    "window.restore",
    "window.center",
    "window.left-third",
    "window.center-third",
    "window.right-third",
    "window.first-two-thirds",
    "window.last-two-thirds",
    "window.next-screen",
    "window.previous-screen",
];

impl LayoutCommand {
    /// The command ids the front end and the platform layer agree on.
    pub fn as_str(self) -> &'static str {
        match self {
            LayoutCommand::LeftHalf => "window.left-half",
            LayoutCommand::RightHalf => "window.right-half",
            LayoutCommand::TopHalf => "window.top-half",
            LayoutCommand::BottomHalf => "window.bottom-half",
            LayoutCommand::TopLeftQuarter => "window.top-left-quarter",
            LayoutCommand::TopRightQuarter => "window.top-right-quarter",
            LayoutCommand::BottomLeftQuarter => "window.bottom-left-quarter",
            LayoutCommand::BottomRightQuarter => "window.bottom-right-quarter",
            LayoutCommand::Maximize => "window.maximize",
            LayoutCommand::AlmostMaximize => "window.almost-maximize",
            LayoutCommand::MaximizeHeight => "window.maximize-height",
            LayoutCommand::Larger => "window.larger",
            LayoutCommand::Smaller => "window.smaller",
            LayoutCommand::Restore => "window.restore",
            LayoutCommand::Center => "window.center",
            LayoutCommand::LeftThird => "window.left-third",
            LayoutCommand::CenterThird => "window.center-third",
            LayoutCommand::RightThird => "window.right-third",
            LayoutCommand::FirstTwoThirds => "window.first-two-thirds",
            LayoutCommand::LastTwoThirds => "window.last-two-thirds",
            LayoutCommand::NextScreen => "window.next-screen",
            LayoutCommand::PreviousScreen => "window.previous-screen",
            LayoutCommand::MoveToScreen { .. } => "window.move-to-screen",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "window.left-half" => Some(LayoutCommand::LeftHalf),
            "window.right-half" => Some(LayoutCommand::RightHalf),
            "window.top-half" => Some(LayoutCommand::TopHalf),
            "window.bottom-half" => Some(LayoutCommand::BottomHalf),
            "window.top-left-quarter" => Some(LayoutCommand::TopLeftQuarter),
            "window.top-right-quarter" => Some(LayoutCommand::TopRightQuarter),
            "window.bottom-left-quarter" => Some(LayoutCommand::BottomLeftQuarter),
            "window.bottom-right-quarter" => Some(LayoutCommand::BottomRightQuarter),
            "window.maximize" => Some(LayoutCommand::Maximize),
            "window.almost-maximize" => Some(LayoutCommand::AlmostMaximize),
            "window.maximize-height" => Some(LayoutCommand::MaximizeHeight),
            "window.larger" => Some(LayoutCommand::Larger),
            "window.smaller" => Some(LayoutCommand::Smaller),
            "window.restore" => Some(LayoutCommand::Restore),
            "window.center" => Some(LayoutCommand::Center),
            "window.left-third" => Some(LayoutCommand::LeftThird),
            "window.center-third" => Some(LayoutCommand::CenterThird),
            "window.right-third" => Some(LayoutCommand::RightThird),
            "window.first-two-thirds" => Some(LayoutCommand::FirstTwoThirds),
            "window.last-two-thirds" => Some(LayoutCommand::LastTwoThirds),
            "window.next-screen" => Some(LayoutCommand::NextScreen),
            "window.previous-screen" => Some(LayoutCommand::PreviousScreen),
            _ => None,
        }
    }

    /// Every command the panel offers, in the order the list shows them.
    pub fn all() -> Vec<LayoutCommand> {
        vec![
            LayoutCommand::LeftHalf,
            LayoutCommand::RightHalf,
            LayoutCommand::TopHalf,
            LayoutCommand::BottomHalf,
            LayoutCommand::TopLeftQuarter,
            LayoutCommand::TopRightQuarter,
            LayoutCommand::BottomLeftQuarter,
            LayoutCommand::BottomRightQuarter,
            LayoutCommand::Maximize,
            LayoutCommand::AlmostMaximize,
            LayoutCommand::MaximizeHeight,
            LayoutCommand::Larger,
            LayoutCommand::Smaller,
            LayoutCommand::Restore,
            LayoutCommand::Center,
            LayoutCommand::LeftThird,
            LayoutCommand::CenterThird,
            LayoutCommand::RightThird,
            LayoutCommand::FirstTwoThirds,
            LayoutCommand::LastTwoThirds,
            LayoutCommand::NextScreen,
            LayoutCommand::PreviousScreen,
        ]
    }
}

/// The padding kept around a tiled window, in logical points. A small gap stops
/// the window from touching the screen edge, which is what users expect from a
/// tiling action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Insets {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Default for Insets {
    fn default() -> Self {
        Insets {
            left: 8,
            top: 8,
            right: 8,
            bottom: 8,
        }
    }
}

impl Insets {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Insets {
            left: left.max(0),
            top: top.max(0),
            right: right.max(0),
            bottom: bottom.max(0),
        }
    }

    /// No padding at all.
    pub fn zero() -> Self {
        Insets::new(0, 0, 0, 0)
    }

    /// Shrinks an area by the insets. The result never collapses to zero: a
    /// padding larger than the screen would otherwise produce a rectangle with
    /// a negative size.
    pub fn apply(self, area: Rect) -> Rect {
        let left = area.x.saturating_add(self.left);
        let top = area.y.saturating_add(self.top);
        let right = area.right().saturating_sub(self.right);
        let bottom = area.bottom().saturating_sub(self.bottom);
        Rect {
            x: left.min(right.max(left)),
            y: top.min(bottom.max(top)),
            width: (right - left).max(1),
            height: (bottom - top).max(1),
        }
    }
}

/// The screen a window is currently on.
///
/// The rules, in order:
/// 1. The screen with the largest overlap wins — that is what a user means by
///    "the screen this window is on".
/// 2. A window that overlaps nothing (minimised, or dragged far off-screen)
///    belongs to the screen whose centre is nearest to its centre.
/// 3. With no screens at all there is no answer.
pub fn screen_of(screens: &[Screen], window: &Rect) -> Option<usize> {
    if screens.is_empty() {
        return None;
    }
    let mut best: Option<(usize, i64)> = None;
    for (index, screen) in screens.iter().enumerate() {
        let area = window.intersection_area(&screen.frame);
        if area <= 0 {
            continue;
        }
        let better = match best {
            Some((_, current)) => area > current,
            None => true,
        };
        if better {
            best = Some((index, area));
        }
    }
    if let Some((index, _)) = best {
        return Some(index);
    }

    let (center_x, center_y) = window.center();
    let mut nearest = 0usize;
    let mut best_distance = i64::MAX;
    for (index, screen) in screens.iter().enumerate() {
        let (screen_x, screen_y) = screen.frame.center();
        let delta_x = i64::from(center_x) - i64::from(screen_x);
        let delta_y = i64::from(center_y) - i64::from(screen_y);
        let distance = delta_x * delta_x + delta_y * delta_y;
        if distance < best_distance {
            best_distance = distance;
            nearest = index;
        }
    }
    Some(nearest)
}

/// Half of a length, with the odd point given to the first half. A 1001 point
/// wide screen therefore splits into 501 and 500, and tiling left then right
/// covers the screen exactly.
fn split(length: i32) -> (i32, i32) {
    let first = length - length / 2;
    (first.max(1), (length / 2).max(1))
}

fn split_thirds(length: i32) -> (i32, i32, i32) {
    let base = length / 3;
    let rem = length % 3;
    let first = base + i32::from(rem > 0);
    let second = base + i32::from(rem > 1);
    let third = base;
    (first.max(1), second.max(1), third.max(1))
}

/// The target rectangle for a tiling command inside one area.
///
/// `insets` is applied first, so a tile never touches the dock. Splitting uses
/// [`split`], which keeps the two halves of an odd length from leaving a gap.
pub fn tile(area: Rect, command: LayoutCommand, insets: Insets) -> Rect {
    let area = insets.apply(area);
    let (left_width, right_width) = split(area.width);
    let (top_height, bottom_height) = split(area.height);
    // The trailing edges are computed by subtraction. Both edges are saturated,
    // so a screen reported near the end of the coordinate range still gives a
    // rectangle instead of an overflow.
    let right_x = area.right().saturating_sub(right_width);
    let bottom_y = area.bottom().saturating_sub(bottom_height);
    let (third_left, third_mid, third_right) = split_thirds(area.width);
    let third_mid_x = area.x.saturating_add(third_left);
    let third_right_x = area.right().saturating_sub(third_right);
    match command {
        LayoutCommand::LeftHalf => Rect::new(area.x, area.y, left_width, area.height),
        LayoutCommand::RightHalf => Rect::new(right_x, area.y, right_width, area.height),
        LayoutCommand::TopHalf => Rect::new(area.x, area.y, area.width, top_height),
        LayoutCommand::BottomHalf => Rect::new(area.x, bottom_y, area.width, bottom_height),
        LayoutCommand::TopLeftQuarter => Rect::new(area.x, area.y, left_width, top_height),
        LayoutCommand::TopRightQuarter => Rect::new(right_x, area.y, right_width, top_height),
        LayoutCommand::BottomLeftQuarter => Rect::new(area.x, bottom_y, left_width, bottom_height),
        LayoutCommand::BottomRightQuarter => {
            Rect::new(right_x, bottom_y, right_width, bottom_height)
        }
        LayoutCommand::Maximize => area,
        LayoutCommand::AlmostMaximize => almost_maximized(area),
        LayoutCommand::MaximizeHeight => Rect::new(area.x, area.y, area.width, area.height),
        LayoutCommand::LeftThird => Rect::new(area.x, area.y, third_left, area.height),
        LayoutCommand::CenterThird => Rect::new(third_mid_x, area.y, third_mid, area.height),
        LayoutCommand::RightThird => Rect::new(third_right_x, area.y, third_right, area.height),
        LayoutCommand::FirstTwoThirds => Rect::new(
            area.x,
            area.y,
            third_left.saturating_add(third_mid),
            area.height,
        ),
        LayoutCommand::LastTwoThirds => Rect::new(
            third_mid_x,
            area.y,
            third_mid.saturating_add(third_right),
            area.height,
        ),
        // Center keeps the size; the caller passes the window itself as the
        // thing to centre.
        LayoutCommand::Restore
        | LayoutCommand::Center
        | LayoutCommand::Larger
        | LayoutCommand::Smaller
        | LayoutCommand::NextScreen
        | LayoutCommand::PreviousScreen
        | LayoutCommand::MoveToScreen { .. } => area,
    }
}

/// The rectangle a tiling command produces on one screen.
pub fn layout_on(screen: &Screen, window: &Rect, command: LayoutCommand, insets: Insets) -> Rect {
    let area = screen.usable_area();
    match command {
        LayoutCommand::Center => centered(area, window),
        LayoutCommand::AlmostMaximize => almost_maximized(insets.apply(area)),
        LayoutCommand::MaximizeHeight => maximized_height(insets.apply(area), window),
        LayoutCommand::Larger => scaled_around_center(area, window, 1.1),
        LayoutCommand::Smaller => scaled_around_center(area, window, 0.9),
        LayoutCommand::Restore
        | LayoutCommand::NextScreen
        | LayoutCommand::PreviousScreen
        | LayoutCommand::MoveToScreen { .. } => *window,
        tiling => tile(area, tiling, insets),
    }
}

/// Centered 90% of the usable area.
pub fn almost_maximized(area: Rect) -> Rect {
    let width = (f64::from(area.width) * 0.9).round().max(1.0) as i32;
    let height = (f64::from(area.height) * 0.9).round().max(1.0) as i32;
    centered(area, &Rect::new(area.x, area.y, width, height))
}

/// Keeps the window's horizontal position/width and fills the vertical area.
pub fn maximized_height(area: Rect, window: &Rect) -> Rect {
    let width = window.width.min(area.width).max(1);
    let max_x = area.right().saturating_sub(width);
    let x = window.x.clamp(area.x, max_x.max(area.x));
    Rect::new(x, area.y, width, area.height)
}

/// Scales a window around its center and keeps it clamped to `area`.
pub fn scaled_around_center(area: Rect, window: &Rect, factor: f64) -> Rect {
    let min_w = 200.min(area.width).max(1);
    let min_h = 150.min(area.height).max(1);
    let width = (f64::from(window.width) * factor)
        .round()
        .clamp(f64::from(min_w), f64::from(area.width.max(1))) as i32;
    let height = (f64::from(window.height) * factor)
        .round()
        .clamp(f64::from(min_h), f64::from(area.height.max(1))) as i32;
    let (cx, cy) = window.center();
    let x = cx.saturating_sub(width / 2);
    let y = cy.saturating_sub(height / 2);
    clamp(Rect::new(x, y, width, height), &area)
}

/// Centres a window inside an area, clamped so a window bigger than the area
/// stays aligned with its top-left corner instead of hanging off both edges.
pub fn centered(area: Rect, window: &Rect) -> Rect {
    let width = window.width.min(area.width).max(1);
    let height = window.height.min(area.height).max(1);
    // Saturating: a screen reported at the edge of the coordinate range must
    // not turn a layout command into a panic.
    let x = area.x.saturating_add((area.width - width) / 2);
    let y = area.y.saturating_add((area.height - height) / 2);
    Rect::new(x, y, width, height)
}

/// Moves a window to another screen, keeping where it sat on the old one.
///
/// The relative position is kept as a fraction of the *free* space — the area
/// the window could still move through — so a window in the top-right corner of
/// a 1440x900 screen stays in the top-right corner of a 2560x1440 one instead
/// of drifting towards the middle. A window that already fills its screen has
/// no free space and lands in the top-left corner of the target.
pub fn move_to(target: &Screen, source: &Screen, window: &Rect) -> Rect {
    let source_area = source.usable_area();
    let target_area = target.usable_area();
    if source_area.is_empty() || target_area.is_empty() {
        return centered(target_area, window);
    }
    let width = window.width.min(target_area.width).max(1);
    let height = window.height.min(target_area.height).max(1);
    let free_x = target_area.width - width;
    let free_y = target_area.height - height;
    let offset_x = ratio(window.x, source_area.x, source_area.width, width) * f64::from(free_x);
    let offset_y = ratio(window.y, source_area.y, source_area.height, height) * f64::from(free_y);
    let x = target_area.x.saturating_add(offset_x.round() as i32);
    let y = target_area.y.saturating_add(offset_y.round() as i32);
    Rect::new(x, y, width, height)
}

/// Where a window sits inside the space it could move through, from 0.0 (at the
/// leading edge) to 1.0 (at the trailing edge). A window with no room to move
/// counts as 0.0.
fn ratio(position: i32, area_start: i32, area_length: i32, window_length: i32) -> f64 {
    let free = i64::from(area_length) - i64::from(window_length);
    if free <= 0 {
        return 0.0;
    }
    let offset = i64::from(position) - i64::from(area_start);
    (offset as f64 / free as f64).clamp(0.0, 1.0)
}

/// The next screen in a cycle. The order is the order the platform reported the
/// screens in, which is stable for one session.
pub fn cycle(screens: &[Screen], current: usize, step: i32) -> usize {
    if screens.is_empty() {
        return 0;
    }
    let count = screens.len() as i64;
    let start = (current as i64).rem_euclid(count);
    let moved = (start + i64::from(step)).rem_euclid(count);
    moved as usize
}

/// Applies a command to a window across a set of screens.
///
/// The returned rectangle is snapped to whole device pixels of the target
/// screen and clamped to stay inside its work area, so no command can push a
/// window where the user cannot reach it any more.
pub fn apply(screens: &[Screen], window: &Rect, command: LayoutCommand, insets: Insets) -> Rect {
    let Some(current) = screen_of(screens, window) else {
        return *window;
    };
    let source = &screens[current];
    let target_index = match command {
        LayoutCommand::NextScreen => cycle(screens, current, 1),
        LayoutCommand::PreviousScreen => cycle(screens, current, -1),
        LayoutCommand::MoveToScreen { id } => screens
            .iter()
            .position(|screen| screen.id == id)
            .unwrap_or(current),
        _ => current,
    };
    let target = &screens[target_index];
    let placed = if target_index == current {
        layout_on(target, window, command, insets)
    } else {
        move_to(target, source, window)
    };
    clamp(target.snap(placed), &target.usable_area())
}

/// Keeps a rectangle inside an area. The size is preserved as far as it fits.
pub fn clamp(rect: Rect, area: &Rect) -> Rect {
    let width = geom::fit_size_i32(rect.width, area.width);
    let height = geom::fit_size_i32(rect.height, area.height);
    let x = geom::clamp_origin_in_span(rect.x, i64::from(width), area.x, area.right());
    let y = geom::clamp_origin_in_span(rect.y, i64::from(height), area.y, area.bottom());
    Rect::new(x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One 1440x900 screen at 2x, with a 24 point menu bar at the top.
    fn single() -> Vec<Screen> {
        vec![Screen::new(
            1,
            Rect::new(0, 0, 1440, 900),
            Rect::new(0, 24, 1440, 876),
            2.0,
            true,
        )]
    }

    /// A built-in display plus one to the right, above and with negative
    /// coordinates, as a display arrangement often has.
    fn multi() -> Vec<Screen> {
        vec![
            Screen::new(
                1,
                Rect::new(0, 0, 1440, 900),
                Rect::new(0, 24, 1440, 876),
                2.0,
                true,
            ),
            Screen::without_insets(2, Rect::new(1440, -200, 2560, 1440), 1.0, false),
            Screen::without_insets(3, Rect::new(-1920, 100, 1920, 1080), 1.5, false),
        ]
    }

    fn window() -> Rect {
        Rect::new(100, 100, 800, 500)
    }

    #[test]
    fn halves_cover_the_work_area_exactly() {
        let screens = single();
        let area = screens[0].usable_area();
        let left = tile(area, LayoutCommand::LeftHalf, Insets::zero());
        let right = tile(area, LayoutCommand::RightHalf, Insets::zero());
        assert_eq!(left, Rect::new(0, 24, 720, 876));
        assert_eq!(right, Rect::new(720, 24, 720, 876));
        assert_eq!(left.right(), right.x, "no gap between the halves");
        assert_eq!(right.right(), area.right());

        let top = tile(area, LayoutCommand::TopHalf, Insets::zero());
        let bottom = tile(area, LayoutCommand::BottomHalf, Insets::zero());
        assert_eq!(top.bottom(), bottom.y);
        assert_eq!(bottom.bottom(), area.bottom());
    }

    #[test]
    fn an_odd_length_gives_the_extra_point_to_the_first_half() {
        let area = Rect::new(0, 0, 1001, 901);
        let left = tile(area, LayoutCommand::LeftHalf, Insets::zero());
        let right = tile(area, LayoutCommand::RightHalf, Insets::zero());
        assert_eq!(left.width, 501);
        assert_eq!(right.width, 500);
        assert_eq!(left.right(), right.x);
        assert_eq!(right.right(), 1001);

        let top = tile(area, LayoutCommand::TopHalf, Insets::zero());
        let bottom = tile(area, LayoutCommand::BottomHalf, Insets::zero());
        assert_eq!(top.height, 451);
        assert_eq!(bottom.height, 450);
        assert_eq!(bottom.bottom(), 901);
    }

    #[test]
    fn quarters_sit_in_their_corners() {
        let area = Rect::new(0, 0, 1000, 800);
        let cases = [
            (LayoutCommand::TopLeftQuarter, Rect::new(0, 0, 500, 400)),
            (LayoutCommand::TopRightQuarter, Rect::new(500, 0, 500, 400)),
            (
                LayoutCommand::BottomLeftQuarter,
                Rect::new(0, 400, 500, 400),
            ),
            (
                LayoutCommand::BottomRightQuarter,
                Rect::new(500, 400, 500, 400),
            ),
        ];
        for (command, expected) in cases {
            assert_eq!(tile(area, command, Insets::zero()), expected, "{command:?}");
        }
        // The four quarters together cover the area without overlap.
        let total: i64 = cases
            .iter()
            .map(|(_, rect)| i64::from(rect.width) * i64::from(rect.height))
            .sum();
        assert_eq!(total, 1000 * 800);
    }

    #[test]
    fn insets_keep_a_tile_away_from_the_screen_edge() {
        let area = Rect::new(0, 0, 1000, 800);
        let insets = Insets::new(10, 20, 30, 40);
        assert_eq!(
            tile(area, LayoutCommand::Maximize, insets),
            Rect::new(10, 20, 960, 740)
        );
        assert_eq!(
            tile(area, LayoutCommand::LeftHalf, insets),
            Rect::new(10, 20, 480, 740)
        );
        assert_eq!(
            tile(area, LayoutCommand::BottomRightQuarter, insets),
            Rect::new(490, 390, 480, 370)
        );
    }

    #[test]
    fn insets_larger_than_the_screen_do_not_produce_a_negative_size() {
        let area = Rect::new(0, 0, 100, 100);
        let insets = Insets::new(500, 500, 500, 500);
        let result = tile(area, LayoutCommand::LeftHalf, insets);
        assert!(result.width >= 1);
        assert!(result.height >= 1);
        assert_eq!(Insets::new(-5, -5, -5, -5), Insets::zero());
    }

    #[test]
    fn maximize_uses_the_work_area_and_not_the_frame() {
        let screens = single();
        let result = apply(&screens, &window(), LayoutCommand::Maximize, Insets::zero());
        assert_eq!(result, Rect::new(0, 24, 1440, 876));
        assert_eq!(
            apply(&screens, &window(), LayoutCommand::LeftHalf, Insets::zero()),
            Rect::new(0, 24, 720, 876)
        );
    }

    #[test]
    fn center_keeps_the_size_and_clamps_an_oversized_window() {
        let screens = single();
        let result = apply(
            &screens,
            &Rect::new(0, 0, 400, 300),
            LayoutCommand::Center,
            Insets::zero(),
        );
        assert_eq!(result, Rect::new(520, 312, 400, 300));

        // Bigger than the work area: it is shrunk to the area and stays put.
        let huge = apply(
            &screens,
            &Rect::new(0, 0, 4000, 3000),
            LayoutCommand::Center,
            Insets::zero(),
        );
        assert_eq!(huge, Rect::new(0, 24, 1440, 876));
    }

    #[test]
    fn the_screen_with_the_largest_overlap_owns_the_window() {
        let screens = multi();
        assert_eq!(screen_of(&screens, &Rect::new(10, 10, 100, 100)), Some(0));
        assert_eq!(screen_of(&screens, &Rect::new(1500, 0, 100, 100)), Some(1));
        assert_eq!(
            screen_of(&screens, &Rect::new(-1900, 200, 100, 100)),
            Some(2)
        );
        // Mostly on screen 2 but overlapping screen 1 as well.
        assert_eq!(screen_of(&screens, &Rect::new(1300, 0, 800, 600)), Some(1));
        assert_eq!(screen_of(&[], &window()), None);
    }

    #[test]
    fn a_window_that_overlaps_nothing_goes_to_the_nearest_screen() {
        let screens = multi();
        assert_eq!(
            screen_of(&screens, &Rect::new(-5000, -5000, 100, 100)),
            Some(2),
            "far to the left, so the left-hand display is nearest"
        );
        assert_eq!(
            screen_of(&screens, &Rect::new(9000, 9000, 100, 100)),
            Some(1)
        );
        assert_eq!(screen_of(&screens, &Rect::new(0, -5000, 10, 10)), Some(0));
    }

    #[test]
    fn negative_coordinates_are_handled_like_positive_ones() {
        let screens = multi();
        let left_screen = screens[2];
        let result = layout_on(
            &left_screen,
            &Rect::new(-1900, 200, 400, 300),
            LayoutCommand::LeftHalf,
            Insets::zero(),
        );
        assert_eq!(result, Rect::new(-1920, 100, 960, 1080));
        assert_eq!(
            layout_on(
                &left_screen,
                &Rect::new(-1900, 200, 400, 300),
                LayoutCommand::Center,
                Insets::zero(),
            ),
            Rect::new(-1160, 490, 400, 300)
        );
    }

    #[test]
    fn moving_to_the_next_screen_keeps_the_relative_position() {
        let screens = multi();
        // Well inside the built-in display, towards its bottom-right.
        let window = Rect::new(900, 400, 400, 400);
        let moved = apply(&screens, &window, LayoutCommand::NextScreen, Insets::zero());
        let source = screens[0].usable_area();
        let target = screens[1].usable_area();
        // The rule keeps the fraction of the *free* space, not of the screen:
        // that is what makes a corner stay a corner on a screen of another
        // size.
        let source_ratio_x =
            f64::from(window.x - source.x) / f64::from(source.width - window.width);
        let moved_ratio_x = f64::from(moved.x - target.x) / f64::from(target.width - moved.width);
        assert!(
            (source_ratio_x - moved_ratio_x).abs() < 0.01,
            "{source_ratio_x} vs {moved_ratio_x}"
        );
        let source_ratio_y =
            f64::from(window.y - source.y) / f64::from(source.height - window.height);
        let moved_ratio_y = f64::from(moved.y - target.y) / f64::from(target.height - moved.height);
        assert!(
            (source_ratio_y - moved_ratio_y).abs() < 0.01,
            "{source_ratio_y} vs {moved_ratio_y}"
        );
        assert!(moved.x >= target.x && moved.right() <= target.right());
        assert_eq!(moved.width, window.width, "the size is kept");
        assert_eq!(moved.height, window.height);

        // A window at the very top-left of the work area stays at the very
        // top-left, and one in the bottom-right corner stays in that corner.
        let corner = apply(
            &screens,
            &Rect::new(0, 24, 400, 300),
            LayoutCommand::NextScreen,
            Insets::zero(),
        );
        assert_eq!((corner.x, corner.y), (target.x, target.y));
        let far_corner = apply(
            &screens,
            &Rect::new(source.right() - 400, source.bottom() - 300, 400, 300),
            LayoutCommand::NextScreen,
            Insets::zero(),
        );
        assert_eq!(
            (far_corner.right(), far_corner.bottom()),
            (target.right(), target.bottom())
        );
    }

    #[test]
    fn the_screen_cycle_wraps_in_both_directions() {
        let screens = multi();
        assert_eq!(cycle(&screens, 0, 1), 1);
        assert_eq!(cycle(&screens, 1, 1), 2);
        assert_eq!(cycle(&screens, 2, 1), 0);
        assert_eq!(cycle(&screens, 0, -1), 2);
        assert_eq!(cycle(&screens, 0, 4), 1);
        assert_eq!(cycle(&screens, 0, -4), 2);
        assert_eq!(cycle(&screens, 5, 1), 0, "an out-of-range index wraps");
        assert_eq!(cycle(&[], 0, 1), 0);
        let one = single();
        assert_eq!(cycle(&one, 0, 1), 0);
        assert_eq!(
            apply(&one, &window(), LayoutCommand::NextScreen, Insets::zero()),
            window(),
            "with one screen the window stays where it is"
        );
    }

    #[test]
    fn move_to_screen_uses_the_id_and_ignores_an_unknown_one() {
        let screens = multi();
        let moved = apply(
            &screens,
            &window(),
            LayoutCommand::MoveToScreen { id: 3 },
            Insets::zero(),
        );
        let target = screens[2].usable_area();
        assert!(moved.x >= target.x && moved.right() <= target.right());
        assert!(moved.y >= target.y && moved.bottom() <= target.bottom());

        let unknown = apply(
            &screens,
            &window(),
            LayoutCommand::MoveToScreen { id: 99 },
            Insets::zero(),
        );
        assert_eq!(unknown, window(), "an unknown id changes nothing");
    }

    #[test]
    fn a_moved_window_is_clamped_inside_the_target_work_area() {
        let screens = multi();
        // A window near the bottom-right of the built-in display, moving to a
        // screen that starts above the origin and has other insets.
        let result = apply(
            &screens,
            &Rect::new(1000, 700, 400, 200),
            LayoutCommand::NextScreen,
            Insets::zero(),
        );
        let target = screens[1].usable_area();
        assert!(result.x >= target.x);
        assert!(result.y >= target.y);
        assert!(result.right() <= target.right());
        assert!(result.bottom() <= target.bottom());
        assert!(result.width >= 1 && result.height >= 1);

        // The same window moved left, onto the display with negative
        // coordinates and a 1.5x scale.
        let left = apply(
            &screens,
            &Rect::new(100, 700, 900, 700),
            LayoutCommand::PreviousScreen,
            Insets::zero(),
        );
        let target = screens[2].usable_area();
        assert!(left.x >= target.x && left.right() <= target.right());
        assert!(left.y >= target.y && left.bottom() <= target.bottom());
    }

    #[test]
    fn a_non_integer_scale_snaps_to_whole_device_pixels() {
        let screen = Screen::without_insets(1, Rect::new(0, 0, 1707, 960), 1.5, true);
        let snapped = screen.snap(Rect::new(11, 13, 100, 50));
        // At 1.5x, a point coordinate has to be even to land on a whole pixel.
        assert_eq!(snapped.x % 2, 0);
        assert_eq!(snapped.y % 2, 0);
        assert!(snapped.width > 0 && snapped.height > 0);

        let scaled = Screen::without_insets(2, Rect::new(0, 0, 1000, 1000), 1.25, false);
        let snapped = scaled.snap(Rect::new(3, 3, 100, 100));
        assert_eq!(snapped.x % 4, 0);
        assert_eq!(snapped.y % 4, 0);
    }

    #[test]
    fn a_broken_scale_factor_falls_back_to_one() {
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let screen = Screen::without_insets(1, Rect::new(0, 0, 100, 100), scale, true);
            assert_eq!(screen.effective_scale(), 1.0);
            assert_eq!(screen.snap(Rect::new(3, 4, 5, 6)), Rect::new(3, 4, 5, 6));
        }
    }

    #[test]
    fn a_screen_without_a_work_area_falls_back_to_its_frame() {
        let screen = Screen::new(
            1,
            Rect::new(0, 0, 1000, 800),
            Rect::new(0, 0, 0, 0),
            1.0,
            true,
        );
        assert_eq!(screen.usable_area(), Rect::new(0, 0, 1000, 800));
        let screens = vec![screen];
        assert_eq!(
            apply(&screens, &window(), LayoutCommand::Maximize, Insets::zero()),
            Rect::new(0, 0, 1000, 800)
        );
    }

    #[test]
    fn a_docked_window_larger_than_the_target_screen_is_shrunk() {
        let screens = vec![
            Screen::without_insets(1, Rect::new(0, 0, 2560, 1440), 1.0, true),
            Screen::without_insets(2, Rect::new(2560, 0, 800, 600), 1.0, false),
        ];
        let moved = apply(
            &screens,
            &Rect::new(0, 0, 2000, 1200),
            LayoutCommand::NextScreen,
            Insets::zero(),
        );
        assert_eq!(moved.width, 800);
        assert_eq!(moved.height, 600);
        assert_eq!(moved, Rect::new(2560, 0, 800, 600));
    }

    #[test]
    fn with_no_screens_the_window_is_left_alone() {
        assert_eq!(
            apply(&[], &window(), LayoutCommand::LeftHalf, Insets::zero()),
            window()
        );
        assert_eq!(
            apply(&[], &window(), LayoutCommand::NextScreen, Insets::zero()),
            window()
        );
    }

    #[test]
    fn commands_are_addressable_by_id() {
        for command in LayoutCommand::all() {
            let parsed = LayoutCommand::parse(command.as_str()).expect("parses");
            assert_eq!(parsed, command);
            assert!(!command.as_str().is_empty());
        }
        assert_eq!(
            LayoutCommand::parse("window.left-half"),
            Some(LayoutCommand::LeftHalf)
        );
        assert_eq!(LayoutCommand::parse(""), None);
        assert_eq!(LayoutCommand::parse("left-half"), None);
        assert_eq!(LayoutCommand::parse("window.MOVE-TO-SCREEN"), None);
        assert_eq!(
            LayoutCommand::MoveToScreen { id: 2 }.as_str(),
            "window.move-to-screen"
        );
        // The panel needs a target argument for this one, so parsing it from a
        // bare id is not offered.
        assert_eq!(LayoutCommand::parse("window.move-to-screen"), None);
    }

    #[test]
    fn rectangles_report_overlap_and_containment() {
        let a = Rect::new(0, 0, 100, 100);
        let b = Rect::new(50, 50, 100, 100);
        assert_eq!(a.intersection_area(&b), 2500);
        assert_eq!(a.intersection_area(&Rect::new(200, 0, 10, 10)), 0);
        assert!(a.contains_point(0, 0));
        assert!(!a.contains_point(100, 100), "the right edge is exclusive");
        assert!(!a.contains_point(-1, 0));
        assert!(Rect::new(0, 0, 0, 10).is_empty());
        assert_eq!(Rect::new(0, 0, -5, -5), Rect::new(0, 0, 0, 0));
        assert_eq!(Rect::new(10, 20, 30, 40).center(), (25, 40));
        assert_eq!(Rect::new(0, 0, i32::MAX, 10).right(), i32::MAX);
    }

    #[test]
    fn layout_round_trips_through_serialization() {
        let screen = single()[0];
        let json = serde_json::to_string(&screen).expect("serialize");
        assert_eq!(
            serde_json::from_str::<Screen>(&json).expect("deserialize"),
            screen
        );
        let command = LayoutCommand::BottomRightQuarter;
        let json = serde_json::to_string(&command).expect("serialize");
        assert_eq!(json, "\"bottom_right_quarter\"");
        assert_eq!(
            serde_json::from_str::<LayoutCommand>(&json).expect("deserialize"),
            command
        );
        let insets = Insets::new(4, 5, 6, 7);
        let json = serde_json::to_string(&insets).expect("serialize");
        assert_eq!(
            serde_json::from_str::<Insets>(&json).expect("deserialize"),
            insets
        );
    }

    /// A screen reported at the edge of the coordinate range — a virtual
    /// desktop far off in one direction — must not turn a command into a
    /// panic, and must still produce a usable rectangle.
    #[test]
    fn extreme_coordinates_never_panic() {
        let screens = vec![
            Screen::without_insets(
                1,
                Rect::new(i32::MIN / 2, i32::MIN / 2, 2000, 1000),
                1.0,
                true,
            ),
            Screen::without_insets(
                2,
                Rect::new(i32::MAX - 2000, i32::MAX - 1000, 2000, 1000),
                2.0,
                false,
            ),
        ];
        for command in LayoutCommand::all() {
            for window in [
                Rect::new(i32::MIN / 2 + 10, i32::MIN / 2 + 10, 500, 400),
                Rect::new(i32::MAX - 2100, i32::MAX - 1100, 500, 400),
                Rect::new(0, 0, i32::MAX, i32::MAX),
            ] {
                let result = apply(&screens, &window, command, Insets::default());
                assert!(result.width >= 1 && result.height >= 1, "{command:?}");
            }
        }
        let area = Rect::new(i32::MAX - 100, i32::MAX - 100, 200, 200);
        assert_eq!(
            centered(area, &Rect::new(0, 0, 10, 10)),
            Rect::new(i32::MAX - 5, i32::MAX - 5, 10, 10)
        );
        assert_eq!(
            clamp(Rect::new(i32::MIN, i32::MIN, 10, 10), &area),
            Rect::new(i32::MAX - 100, i32::MAX - 100, 10, 10)
        );
        // At the very end of the range the right edge saturates, so the inset
        // area is shorter than the padding would normally leave. It is still a
        // usable rectangle, which is the point.
        let inset = Insets::default().apply(area);
        assert_eq!(inset.x, i32::MAX - 92);
        assert_eq!(inset.right(), i32::MAX - 8);
        assert!(inset.width >= 1 && inset.height >= 1);
    }

    #[test]
    fn thirds_cover_the_work_area_without_gaps() {
        let area = Rect::new(0, 0, 1000, 800);
        let left = tile(area, LayoutCommand::LeftThird, Insets::zero());
        let center = tile(area, LayoutCommand::CenterThird, Insets::zero());
        let right = tile(area, LayoutCommand::RightThird, Insets::zero());
        assert_eq!(left, Rect::new(0, 0, 334, 800));
        assert_eq!(center, Rect::new(334, 0, 333, 800));
        assert_eq!(right, Rect::new(667, 0, 333, 800));
        assert_eq!(left.right(), center.x);
        assert_eq!(center.right(), right.x);
        assert_eq!(right.right(), area.right());

        let first_two = tile(area, LayoutCommand::FirstTwoThirds, Insets::zero());
        let last_two = tile(area, LayoutCommand::LastTwoThirds, Insets::zero());
        assert_eq!(first_two, Rect::new(0, 0, 667, 800));
        assert_eq!(last_two, Rect::new(334, 0, 666, 800));
        assert_eq!(first_two.width + right.width, area.width);
        assert_eq!(left.width + last_two.width, area.width);
    }

    #[test]
    fn hotkey_command_ids_match_all_commands() {
        let all_ids: Vec<&'static str> = LayoutCommand::all()
            .into_iter()
            .map(LayoutCommand::as_str)
            .collect();
        assert_eq!(all_ids.as_slice(), HOTKEY_COMMAND_IDS);
        assert_eq!(
            LayoutCommand::parse("window.restore"),
            Some(LayoutCommand::Restore)
        );
        assert_eq!(
            apply(&single(), &window(), LayoutCommand::Restore, Insets::zero()),
            window()
        );
    }

    #[test]
    fn rectangle_commands_almost_max_height_and_resize() {
        let screen = Screen::without_insets(1, Rect::new(0, 0, 1000, 800), 1.0, true);
        let window = Rect::new(200, 200, 500, 400);

        let almost = layout_on(
            &screen,
            &window,
            LayoutCommand::AlmostMaximize,
            Insets::zero(),
        );
        assert_eq!(almost, Rect::new(50, 40, 900, 720));

        let tall = layout_on(
            &screen,
            &window,
            LayoutCommand::MaximizeHeight,
            Insets::zero(),
        );
        assert_eq!(tall, Rect::new(200, 0, 500, 800));

        let bigger = layout_on(&screen, &window, LayoutCommand::Larger, Insets::zero());
        assert_eq!(bigger.width, 550);
        assert_eq!(bigger.height, 440);

        let smaller = layout_on(&screen, &window, LayoutCommand::Smaller, Insets::zero());
        assert_eq!(smaller.width, 450);
        assert_eq!(smaller.height, 360);
    }
}
