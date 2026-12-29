//! Reusable native overlay surface for short-lived screen tools.
//!
//! It owns a transparent full-screen input shield and a click-through visual
//! card. Callers submit a small retained scene and semantic key/button events;
//! the module knows nothing about color picking. All callers must still run in
//! a helper process because windows and screen input are privileged native
//! capabilities.

use std::sync::mpsc::Receiver;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod unsupported;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use unsupported as imp;
#[cfg(target_os = "windows")]
use windows as imp;

pub use imp::{finish_helper, prepare_helper, run_helper_loop};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeight {
    Regular,
    Medium,
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlignment {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneItem {
    Fill {
        rect: Rect,
        radius: i32,
        color: Rgb,
    },
    Pixels {
        rect: Rect,
        columns: usize,
        rows: usize,
        cell: i32,
        pixels: Vec<Rgb>,
        hotspot: Option<(usize, usize)>,
    },
    Text {
        rect: Rect,
        text: String,
        size: i32,
        weight: FontWeight,
        color: Rgb,
        monospaced: bool,
        alignment: TextAlignment,
    },
}

/// A logical-pixel display list. Platforms scale it with the display DPI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub width: i32,
    pub height: i32,
    pub items: Vec<SceneItem>,
}

impl Scene {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width: width.max(1),
            height: height.max(1),
            items: Vec::new(),
        }
    }

    pub fn fill(&mut self, rect: Rect, radius: i32, color: Rgb) {
        self.items.push(SceneItem::Fill {
            rect,
            radius: radius.max(0),
            color,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        rect: Rect,
        text: impl Into<String>,
        size: i32,
        weight: FontWeight,
        color: Rgb,
        monospaced: bool,
        alignment: TextAlignment,
    ) {
        self.items.push(SceneItem::Text {
            rect,
            text: text.into(),
            size: size.max(1),
            weight,
            color,
            monospaced,
            alignment,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pixels(
        &mut self,
        rect: Rect,
        columns: usize,
        rows: usize,
        cell: i32,
        pixels: Vec<Rgb>,
        hotspot: Option<(usize, usize)>,
    ) {
        self.items.push(SceneItem::Pixels {
            rect,
            columns,
            rows,
            cell: cell.max(1),
            pixels,
            hotspot,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub command: bool,
}

impl Modifiers {
    pub const fn none(self) -> bool {
        !(self.shift || self.control || self.alt || self.command)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalKey {
    A,
    C,
    D,
    S,
    W,
    Digit1,
    Digit2,
    Digit3,
    Space,
    Tab,
    Enter,
    Escape,
    Shift,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayEvent {
    KeyPressed {
        key: PhysicalKey,
        modifiers: Modifiers,
        repeat: bool,
    },
    ButtonPressed {
        button: PointerButton,
        modifiers: Modifiers,
    },
    FocusLost,
}

pub struct Overlay {
    inner: imp::Overlay,
    receiver: Receiver<OverlayEvent>,
}

pub fn show() -> Result<Overlay, crate::screen_capture::ScreenError> {
    let (sender, receiver) = std::sync::mpsc::channel();
    imp::Overlay::show(sender).map(|inner| Overlay { inner, receiver })
}

/// Lets a freshly spawned helper take foreground input. Windows otherwise
/// rejects `SetForegroundWindow` from a process that was not the last input
/// owner; macOS activation is handled by its native window.
pub fn allow_helper_foreground(process_id: u32) {
    imp::allow_helper_foreground(process_id);
}

impl Overlay {
    pub fn update(&self, scene: Scene) {
        self.inner.update(scene);
    }

    pub fn try_next_event(&self) -> Option<OverlayEvent> {
        self.inner.poll();
        self.receiver.try_recv().ok()
    }

    pub fn hide(&self) {
        self.inner.hide();
    }

    pub fn clear(&self) {
        self.inner.clear();
    }
}
