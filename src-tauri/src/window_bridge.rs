use flickdash_core::window_layout::Rect;
use flickdash_platform::window_ops::WindowRect;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
