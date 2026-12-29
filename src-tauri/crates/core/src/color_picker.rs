//! Colors and pixel blocks for the global color picker.
//!
//! The picker samples what the compositor put on the screen, so every value in
//! here is an 8-bit sRGB sample of a desktop pixel. The module only formats
//! and compares colors; it never talks to a screen, which keeps the rules
//! testable on every platform.

/// An 8-bit sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses the canonical `#RRGGBB` form used for persisted recent colors
    /// and helper messages.
    pub fn parse_hex(value: &str) -> Option<Self> {
        let hex = value.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        Some(Self {
            r: u8::from_str_radix(&hex[0..2], 16).ok()?,
            g: u8::from_str_radix(&hex[2..4], 16).ok()?,
            b: u8::from_str_radix(&hex[4..6], 16).ok()?,
        })
    }

    /// The color as `#RRGGBB`, the format the picker copies.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// The color as `rgb(r, g, b)`.
    pub fn to_rgb_string(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    /// The color as `hsl(h, s%, l%)` with the hue in degrees.
    pub fn to_hsl_string(self) -> String {
        let hsl = self.to_hsl();
        format!(
            "hsl({:.0}, {:.0}%, {:.0}%)",
            hsl.h,
            hsl.s * 100.0,
            hsl.l * 100.0
        )
    }

    /// Converts the color to hue, saturation and lightness.
    pub fn to_hsl(self) -> Hsl {
        let max = f64::from(self.r.max(self.g).max(self.b)) / 255.0;
        let min = f64::from(self.r.min(self.g).min(self.b)) / 255.0;
        let lightness = (max + min) / 2.0;
        if (max - min).abs() < f64::EPSILON {
            return Hsl {
                h: 0.0,
                s: 0.0,
                l: lightness,
            };
        }
        let delta = max - min;
        let saturation = if lightness > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        let red = f64::from(self.r) / 255.0;
        let green = f64::from(self.g) / 255.0;
        let blue = f64::from(self.b) / 255.0;
        let hue = if max == red {
            (green - blue) / delta
        } else if max == green {
            (blue - red) / delta + 2.0
        } else {
            (red - green) / delta + 4.0
        };
        let mut hue = hue * 60.0;
        if hue < 0.0 {
            hue += 360.0;
        }
        Hsl {
            h: hue,
            s: saturation,
            l: lightness,
        }
    }
}

/// A color in hue, saturation and lightness. The hue is in degrees, the
/// saturation and the lightness are in the range `0..=1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

impl Hsl {
    /// Converts hue, saturation and lightness back to an 8-bit color.
    pub fn to_rgb8(self) -> Rgb8 {
        let chroma = (1.0 - (2.0 * self.l - 1.0).abs()) * self.s;
        let hue = self.h.rem_euclid(360.0) / 60.0;
        let second = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
        let (r, g, b) = match hue as u32 {
            0 => (chroma, second, 0.0),
            1 => (second, chroma, 0.0),
            2 => (0.0, chroma, second),
            3 => (0.0, second, chroma),
            4 => (second, 0.0, chroma),
            _ => (chroma, 0.0, second),
        };
        let offset = self.l - chroma / 2.0;
        let to_byte = |value: f64| ((value + offset).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        Rgb8 {
            r: to_byte(r),
            g: to_byte(g),
            b: to_byte(b),
        }
    }
}

/// The way a color is written out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFormat {
    Hex,
    Rgb,
    Hsl,
}

impl ColorFormat {
    /// The order used by Shift and the number shortcuts.
    pub const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Hsl];

    /// The value stored in preferences and carried by the helper protocol.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Rgb => "rgb",
            Self::Hsl => "hsl",
        }
    }

    /// The short label shown in the picker.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hex => "HEX",
            Self::Rgb => "RGB",
            Self::Hsl => "HSL",
        }
    }

    /// Parses the only values accepted from disk or a helper process.
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.key().eq_ignore_ascii_case(value))
    }

    /// The next format in the fixed Shift cycle.
    pub fn next(self) -> Self {
        match self {
            Self::Hex => Self::Rgb,
            Self::Rgb => Self::Hsl,
            Self::Hsl => Self::Hex,
        }
    }
}

/// Writes a color in the requested format.
pub fn format_color(color: Rgb8, format: ColorFormat) -> String {
    match format {
        ColorFormat::Hex => color.to_hex(),
        ColorFormat::Rgb => color.to_rgb_string(),
        ColorFormat::Hsl => color.to_hsl_string(),
    }
}

/// How many recently copied colors the picker remembers.
pub const RECENT_COLOR_LIMIT: usize = 8;

/// A deduplicated, newest-first list of recently copied colors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentColors {
    colors: Vec<Rgb8>,
}

impl RecentColors {
    /// Parses the comma-separated `#RRGGBB` value stored in preferences.
    /// Malformed entries and duplicates are ignored instead of failing the
    /// whole picker.
    pub fn parse(value: &str) -> Self {
        let mut colors = Vec::new();
        for part in value.split(',') {
            let Some(color) = Rgb8::parse_hex(part.trim()) else {
                continue;
            };
            if colors.contains(&color) {
                continue;
            }
            colors.push(color);
            if colors.len() == RECENT_COLOR_LIMIT {
                break;
            }
        }
        Self { colors }
    }

    pub fn encode(&self) -> String {
        self.colors
            .iter()
            .map(|color| color.to_hex())
            .collect::<Vec<_>>()
            .join(",")
    }

    pub fn record(&mut self, color: Rgb8) {
        self.colors.retain(|existing| *existing != color);
        self.colors.insert(0, color);
        self.colors.truncate(RECENT_COLOR_LIMIT);
    }

    pub fn colors(&self) -> &[Rgb8] {
        &self.colors
    }
}

/// A device pixel coordinate local to the display being sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelPoint {
    pub x: u32,
    pub y: u32,
}

/// The color currently shown in the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerReading {
    pub color: Rgb8,
    pub coordinate: PixelPoint,
}

/// A pointer-independent movement in device pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Actions the native input layer can ask the picker to perform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerGesture {
    Confirm,
    Cancel,
    ToggleFreeze,
    NextRecent,
    CycleFormat,
    SelectFormat(ColorFormat),
    Move(PickerDirection),
}

/// A validated request that the host turns into clipboard text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommitRequest {
    pub color: Rgb8,
    pub format: ColorFormat,
}

/// What changed after a gesture. Native code reacts to this value but does not
/// make policy decisions of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerOutcome {
    None,
    FormatChanged(ColorFormat),
    Freeze(bool),
    RecentChanged(Option<usize>),
    Confirm(CommitRequest),
    Cancel,
    Move(PickerDirection),
}

/// Clipboard submission is a one-way transition: once confirmed, late cancel
/// input cannot race a write that is already in progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyState {
    Selecting,
    Committing,
    Copied,
}

/// The picker rules shared by both operating systems.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerState {
    format: ColorFormat,
    reading: Option<PickerReading>,
    copy: CopyState,
    frozen: bool,
    recent: Vec<Rgb8>,
    history_index: Option<usize>,
}

impl PickerState {
    pub fn new(format: ColorFormat) -> Self {
        Self {
            format,
            reading: None,
            copy: CopyState::Selecting,
            frozen: false,
            recent: Vec::new(),
            history_index: None,
        }
    }

    /// Builds a picker with the persisted recent colors, newest first.
    pub fn with_recent(mut self, recent: impl IntoIterator<Item = Rgb8>) -> Self {
        let mut colors = Vec::new();
        for color in recent {
            if colors.contains(&color) {
                continue;
            }
            colors.push(color);
            if colors.len() == RECENT_COLOR_LIMIT {
                break;
            }
        }
        self.recent = colors;
        self
    }

    pub fn format(&self) -> ColorFormat {
        self.format
    }

    pub fn reading(&self) -> Option<PickerReading> {
        self.reading
    }

    pub fn copy_state(&self) -> CopyState {
        self.copy
    }

    pub fn frozen(&self) -> bool {
        self.frozen
    }

    pub fn recent(&self) -> &[Rgb8] {
        &self.recent
    }

    pub fn history_index(&self) -> Option<usize> {
        self.history_index
    }

    /// The color currently shown and committed. A selected recent color wins
    /// over the live sample until the pointer or keyboard movement resumes
    /// live picking.
    pub fn selected_color(&self) -> Option<Rgb8> {
        self.history_index
            .and_then(|index| self.recent.get(index).copied())
            .or_else(|| self.reading.map(|reading| reading.color))
    }

    /// Records a color captured at `coordinate`. Samples that arrive after the
    /// user confirmed cannot replace the value being committed. Only pointer
    /// movement leaves a recent-color preview; content changing under a still
    /// pointer refreshes the live reading behind it.
    pub fn update_reading(&mut self, reading: PickerReading) -> bool {
        if self.copy != CopyState::Selecting || self.reading == Some(reading) {
            return false;
        }
        let moved = self
            .reading
            .is_none_or(|previous| previous.coordinate != reading.coordinate);
        if moved {
            self.history_index = None;
        }
        self.reading = Some(reading);
        true
    }

    /// Applies one semantic gesture and returns the resulting side effect.
    pub fn apply(&mut self, gesture: PickerGesture) -> PickerOutcome {
        if self.copy != CopyState::Selecting {
            return PickerOutcome::None;
        }
        match gesture {
            PickerGesture::Cancel => {
                self.copy = CopyState::Committing;
                PickerOutcome::Cancel
            }
            PickerGesture::ToggleFreeze => {
                self.history_index = None;
                self.frozen = !self.frozen;
                PickerOutcome::Freeze(self.frozen)
            }
            PickerGesture::NextRecent => {
                if self.recent.is_empty() {
                    return PickerOutcome::None;
                }
                self.history_index = match self.history_index {
                    None => Some(0),
                    Some(index) if index + 1 < self.recent.len() => Some(index + 1),
                    Some(_) => None,
                };
                PickerOutcome::RecentChanged(self.history_index)
            }
            PickerGesture::Move(direction) => {
                self.history_index = None;
                PickerOutcome::Move(direction)
            }
            PickerGesture::Confirm => self
                .selected_color()
                .map(|color| {
                    self.copy = CopyState::Committing;
                    PickerOutcome::Confirm(CommitRequest {
                        color,
                        format: self.format,
                    })
                })
                .unwrap_or(PickerOutcome::None),
            PickerGesture::SelectFormat(format) => self.change_format(format),
            PickerGesture::CycleFormat => self.change_format(self.format.next()),
        }
    }

    fn change_format(&mut self, format: ColorFormat) -> PickerOutcome {
        if format == self.format {
            return PickerOutcome::None;
        }
        self.format = format;
        PickerOutcome::FormatChanged(format)
    }

    /// Marks a successful host clipboard write. A failed write leaves the
    /// picker ending and is reported through the stable clipboard error code.
    pub fn clipboard_written(&mut self) {
        if self.copy == CopyState::Committing {
            self.copy = CopyState::Copied;
        }
    }
}

/// The pixels around the pointer, with the pixel under the pointer marked.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorGrid {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Rgb8>,
    pub hotspot_x: usize,
    pub hotspot_y: usize,
}

impl ColorGrid {
    /// Builds a grid from row-major RGBA samples.
    pub fn from_rgba(
        width: usize,
        height: usize,
        rgba: &[u8],
        hotspot_x: usize,
        hotspot_y: usize,
    ) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return None;
        }
        let mut pixels = Vec::with_capacity(width * height);
        for index in 0..width * height {
            let offset = index * 4;
            pixels.push(Rgb8::new(rgba[offset], rgba[offset + 1], rgba[offset + 2]));
        }
        Some(Self {
            width,
            height,
            pixels,
            hotspot_x,
            hotspot_y,
        })
    }

    /// The pixel under the pointer.
    pub fn center(&self) -> Option<Rgb8> {
        self.pixel(self.hotspot_x, self.hotspot_y)
    }

    /// The pixel at a position inside the grid.
    pub fn pixel(&self, x: usize, y: usize) -> Option<Rgb8> {
        if x >= self.width || y >= self.height {
            return None;
        }
        self.pixels.get(y * self.width + x).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(left: f64, right: f64, tolerance: f64) {
        assert!(
            (left - right).abs() <= tolerance,
            "expected {right}, got {left} (tolerance {tolerance})"
        );
    }

    #[test]
    fn writes_the_three_formats() {
        let color = Rgb8::new(18, 52, 86);
        assert_eq!(color.to_hex(), "#123456");
        assert_eq!(color.to_rgb_string(), "rgb(18, 52, 86)");
        assert_eq!(color.to_hsl_string(), "hsl(210, 65%, 20%)");
        assert_eq!(format_color(color, ColorFormat::Hex), "#123456");
        assert_eq!(format_color(color, ColorFormat::Rgb), "rgb(18, 52, 86)");
        assert_eq!(format_color(color, ColorFormat::Hsl), "hsl(210, 65%, 20%)");
    }

    #[test]
    fn converts_primaries_to_hue_saturation_lightness() {
        let red = Rgb8::new(255, 0, 0).to_hsl();
        assert_close(red.h, 0.0, 0.001);
        assert_close(red.s, 1.0, 0.001);
        assert_close(red.l, 0.5, 0.001);

        let green = Rgb8::new(0, 255, 0).to_hsl();
        assert_close(green.h, 120.0, 0.001);
        let blue = Rgb8::new(0, 0, 255).to_hsl();
        assert_close(blue.h, 240.0, 0.001);

        let grey = Rgb8::new(128, 128, 128).to_hsl();
        assert_close(grey.h, 0.0, 0.001);
        assert_close(grey.s, 0.0, 0.001);
        assert_close(grey.l, 128.0 / 255.0, 0.001);
    }

    #[test]
    fn hue_wraps_around_zero() {
        let near_red = Rgb8::new(255, 0, 1).to_hsl();
        assert!(near_red.h > 359.0, "hue was {}", near_red.h);
        let wrapped = Hsl {
            h: near_red.h,
            s: near_red.s,
            l: near_red.l,
        }
        .to_rgb8();
        assert_eq!(wrapped, Rgb8::new(255, 0, 1));
    }

    #[test]
    fn hsl_round_trips_through_srgb() {
        for color in [
            Rgb8::new(255, 0, 0),
            Rgb8::new(0, 255, 0),
            Rgb8::new(0, 0, 255),
            Rgb8::new(18, 52, 86),
            Rgb8::new(200, 200, 200),
            Rgb8::new(1, 2, 3),
        ] {
            assert_eq!(color.to_hsl().to_rgb8(), color, "{color:?}");
        }
    }

    #[test]
    fn reads_the_pixel_under_the_pointer() {
        let rgba = vec![
            10, 20, 30, 255, 40, 50, 60, 255, 70, 80, 90, 255, 100, 110, 120, 255,
        ];
        let grid = ColorGrid::from_rgba(2, 2, &rgba, 1, 1).expect("grid");
        assert_eq!(grid.center(), Some(Rgb8::new(100, 110, 120)));
        assert_eq!(grid.pixel(0, 0), Some(Rgb8::new(10, 20, 30)));
        assert_eq!(grid.pixel(2, 0), None);
    }

    #[test]
    fn rejects_a_block_that_is_too_short() {
        assert!(ColorGrid::from_rgba(2, 2, &[0, 0, 0, 255], 0, 0).is_none());
        assert!(ColorGrid::from_rgba(0, 0, &[], 0, 0).is_none());
    }

    #[test]
    fn formats_cycle_in_a_fixed_order_and_only_accept_known_names() {
        assert_eq!(ColorFormat::Hex.next(), ColorFormat::Rgb);
        assert_eq!(ColorFormat::Rgb.next(), ColorFormat::Hsl);
        assert_eq!(ColorFormat::Hsl.next(), ColorFormat::Hex);
        assert_eq!(ColorFormat::parse("rGb"), Some(ColorFormat::Rgb));
        assert_eq!(ColorFormat::parse("oklch"), None);
        assert_eq!(Rgb8::parse_hex("#a0Ff10"), Some(Rgb8::new(160, 255, 16)));
        assert_eq!(Rgb8::parse_hex("a0ff10"), None);
        assert_eq!(Rgb8::parse_hex("#a0ff1"), None);
    }

    #[test]
    fn recent_colors_are_bounded_deduplicated_and_survive_bad_settings_entries() {
        let mut recent = RecentColors::default();
        for value in 0..=RECENT_COLOR_LIMIT {
            recent.record(Rgb8::new(value as u8, value as u8, value as u8));
        }
        recent.record(Rgb8::new(4, 4, 4));
        assert_eq!(recent.colors().len(), RECENT_COLOR_LIMIT);
        assert_eq!(recent.colors()[0], Rgb8::new(4, 4, 4));

        let parsed = RecentColors::parse("#112233, broken, #112233, #445566");
        assert_eq!(
            parsed.colors(),
            &[Rgb8::new(17, 34, 51), Rgb8::new(68, 85, 102)]
        );
        assert_eq!(RecentColors::parse(&parsed.encode()), parsed);
    }

    #[test]
    fn format_changes_emit_persistence_events_only_when_the_value_changes() {
        let mut state = PickerState::new(ColorFormat::Hex);
        assert_eq!(
            state.apply(PickerGesture::CycleFormat),
            PickerOutcome::FormatChanged(ColorFormat::Rgb)
        );
        assert_eq!(
            state.apply(PickerGesture::CycleFormat),
            PickerOutcome::FormatChanged(ColorFormat::Hsl)
        );
        assert_eq!(
            state.apply(PickerGesture::SelectFormat(ColorFormat::Hsl)),
            PickerOutcome::None
        );
        assert_eq!(state.format(), ColorFormat::Hsl);
    }

    #[test]
    fn confirming_uses_the_active_format_and_rejects_late_changes() {
        let color = Rgb8::new(18, 52, 86);
        let mut state = PickerState::new(ColorFormat::Hex);
        state.update_reading(PickerReading {
            color,
            coordinate: PixelPoint { x: 12, y: 34 },
        });
        state.apply(PickerGesture::SelectFormat(ColorFormat::Rgb));
        assert_eq!(
            state.apply(PickerGesture::Confirm),
            PickerOutcome::Confirm(CommitRequest {
                color,
                format: ColorFormat::Rgb,
            })
        );
        assert_eq!(state.copy_state(), CopyState::Committing);
        assert_eq!(state.apply(PickerGesture::Cancel), PickerOutcome::None);
        assert!(!state.update_reading(PickerReading {
            color: Rgb8::new(1, 2, 3),
            coordinate: PixelPoint { x: 0, y: 0 },
        }));
        state.clipboard_written();
        assert_eq!(state.copy_state(), CopyState::Copied);
    }

    #[test]
    fn confirm_without_a_reading_is_a_no_op_and_cancel_is_always_available() {
        let mut state = PickerState::new(ColorFormat::Hex);
        assert_eq!(state.apply(PickerGesture::Confirm), PickerOutcome::None);
        assert_eq!(state.copy_state(), CopyState::Selecting);
        assert_eq!(state.apply(PickerGesture::Cancel), PickerOutcome::Cancel);
    }

    #[test]
    fn freeze_toggles_and_returns_to_live_on_focus_change_gestures() {
        let mut state = PickerState::new(ColorFormat::Hex);
        assert_eq!(
            state.apply(PickerGesture::ToggleFreeze),
            PickerOutcome::Freeze(true)
        );
        assert!(state.frozen());
        assert_eq!(
            state.apply(PickerGesture::ToggleFreeze),
            PickerOutcome::Freeze(false)
        );
        assert!(!state.frozen());
    }

    #[test]
    fn recent_colors_cycle_and_win_until_pointer_movement() {
        let older = Rgb8::new(10, 20, 30);
        let newer = Rgb8::new(40, 50, 60);
        let mut state = PickerState::new(ColorFormat::Hex).with_recent([newer, older]);
        state.update_reading(PickerReading {
            color: Rgb8::new(1, 2, 3),
            coordinate: PixelPoint { x: 1, y: 2 },
        });

        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(Some(0))
        );
        assert_eq!(state.selected_color(), Some(newer));
        assert_eq!(
            state.apply(PickerGesture::Confirm),
            PickerOutcome::Confirm(CommitRequest {
                color: newer,
                format: ColorFormat::Hex,
            })
        );

        let mut state = PickerState::new(ColorFormat::Hex).with_recent([newer, older]);
        state.update_reading(PickerReading {
            color: Rgb8::new(1, 2, 3),
            coordinate: PixelPoint { x: 1, y: 2 },
        });
        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(Some(0))
        );
        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(Some(1))
        );
        assert_eq!(state.selected_color(), Some(older));
        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(None)
        );
        assert_eq!(state.selected_color(), Some(Rgb8::new(1, 2, 3)));

        assert_eq!(
            state.apply(PickerGesture::NextRecent),
            PickerOutcome::RecentChanged(Some(0))
        );
        assert!(state.update_reading(PickerReading {
            color: Rgb8::new(9, 8, 7),
            coordinate: PixelPoint { x: 1, y: 2 },
        }));
        assert_eq!(state.history_index(), Some(0));
        assert_eq!(state.selected_color(), Some(newer));
        assert_eq!(
            state.reading().map(|reading| reading.color),
            Some(Rgb8::new(9, 8, 7))
        );
        assert!(state.update_reading(PickerReading {
            color: Rgb8::new(9, 8, 7),
            coordinate: PixelPoint { x: 2, y: 2 },
        }));
        assert_eq!(state.history_index(), None);
        assert_eq!(state.selected_color(), Some(Rgb8::new(9, 8, 7)));
    }
}
