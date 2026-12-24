//! Dependency-free geometry primitives shared between `flickdash-core` and
//! `flickdash-platform` without pulling C dependencies (such as `rusqlite`)
//! into cross-target builds.

/// Clamps `value` into `[min, max]`, returning `min` when `min > max`.
#[inline]
pub fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    if min > max {
        min
    } else {
        value.clamp(min, max)
    }
}

/// Axis-aligned integer bounds shared across crates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Clamps `rect` origin so it stays inside `bounds`.
#[inline]
pub fn clamp_rect_origin(rect: RectBounds, bounds: RectBounds) -> (i32, i32) {
    let max_x = bounds
        .x
        .saturating_add(bounds.width.saturating_sub(rect.width.max(0)));
    let max_y = bounds
        .y
        .saturating_add(bounds.height.saturating_sub(rect.height.max(0)));
    (
        clamp_i32(rect.x, bounds.x, max_x),
        clamp_i32(rect.y, bounds.y, max_y),
    )
}

/// Scales a coordinate or length by a positive finite DPI factor and rounds.
#[inline]
pub fn scale_round_i32(value: i32, scale: f64) -> i32 {
    if !scale.is_finite() || scale <= 0.0 {
        value
    } else {
        (f64::from(value) * scale).round() as i32
    }
}

/// The right edge of a rectangle, saturating at the end of the range.
#[inline]
pub fn right_i32(bounds: RectBounds) -> i32 {
    bounds.x.saturating_add(bounds.width)
}

/// The bottom edge of a rectangle, saturating at the end of the range.
#[inline]
pub fn bottom_i32(bounds: RectBounds) -> i32 {
    bounds.y.saturating_add(bounds.height)
}

/// Whether a rectangle has any area at all.
#[inline]
pub fn is_empty_rect(bounds: RectBounds) -> bool {
    bounds.width <= 0 || bounds.height <= 0
}

/// Whether a rectangle contains the given point.
///
/// The right and bottom edges are exclusive, and an empty rectangle contains
/// nothing at all.
#[inline]
pub fn contains_point(bounds: RectBounds, x: i32, y: i32) -> bool {
    !is_empty_rect(bounds)
        && x >= bounds.x
        && x < right_i32(bounds)
        && y >= bounds.y
        && y < bottom_i32(bounds)
}

/// The overlap area of two rectangles, in squared units.
#[inline]
pub fn intersection_area(a: RectBounds, b: RectBounds) -> i64 {
    let left = i64::from(a.x.max(b.x));
    let top = i64::from(a.y.max(b.y));
    let right = i64::from(right_i32(a)).min(i64::from(right_i32(b)));
    let bottom = i64::from(bottom_i32(a)).min(i64::from(bottom_i32(b)));
    (right - left).max(0) * (bottom - top).max(0)
}

/// The centre point of a rectangle, rounded down.
#[inline]
pub fn rect_center(bounds: RectBounds) -> (i32, i32) {
    (
        bounds.x.saturating_add(bounds.width / 2),
        bounds.y.saturating_add(bounds.height / 2),
    )
}

/// Clamps a length so it fits into an area, never collapsing to zero.
#[inline]
pub fn fit_size_i32(size: i32, area_length: i32) -> i32 {
    size.min(area_length).max(1)
}

/// Clamps an origin so `origin + size` stays inside the area that starts at
/// `area_start` and is `area_length` long.
///
/// The offset is limited to the integer range, so an area reported far out at
/// the edge of the coordinate space still produces a usable origin.
#[inline]
pub fn clamp_origin_i32(origin: i32, size: i64, area_start: i32, area_length: i64) -> i32 {
    let max_offset = (area_length - size).clamp(0, i64::from(i32::MAX));
    let max = area_start.saturating_add(max_offset as i32);
    clamp_i32(origin, area_start, max)
}

/// Clamps an origin so `origin + size` stays inside the span that starts at
/// `area_start` and ends at `area_end`.
///
/// The far edge is taken as it is given, so a caller that already saturated
/// it keeps exactly that behaviour.
#[inline]
pub fn clamp_origin_in_span(origin: i32, size: i64, area_start: i32, area_end: i32) -> i32 {
    let size = size.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let max = area_end.saturating_sub(size).max(area_start);
    clamp_i32(origin, area_start, max)
}

/// Whether a scale factor is one a platform may report: finite, positive and
/// not unreasonably large.
#[inline]
pub fn is_valid_scale(scale: f64) -> bool {
    scale.is_finite() && scale > 0.0 && scale <= 16.0
}

/// A scale factor that is safe to use, falling back to `1.0`.
#[inline]
pub fn effective_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Rounds a floating point value to an integer, reporting an overflow.
#[inline]
pub fn round_i32(value: f64) -> Option<i32> {
    if !value.is_finite() {
        return None;
    }
    let rounded = value.round();
    if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
        return None;
    }
    Some(rounded as i32)
}

/// Rounds a floating point value to a positive integer, reporting an overflow.
#[inline]
pub fn round_u32(value: f64) -> Option<u32> {
    if !value.is_finite() {
        return None;
    }
    let rounded = value.round();
    if rounded < 1.0 || rounded > f64::from(u32::MAX) {
        return None;
    }
    Some(rounded as u32)
}

/// The nearest point coordinate whose device position is a whole pixel.
///
/// At a 1.5x scale only even coordinates land on a pixel boundary, so the
/// search looks at the neighbours instead of rounding twice: rounding the
/// device value and then rounding back loses the alignment again.
#[inline]
pub fn snap_to_device_pixel(value: i32, scale: f64) -> i32 {
    if (scale - 1.0).abs() < f64::EPSILON {
        return value;
    }
    let mut best = value;
    let mut best_error = f64::INFINITY;
    // Saturating at the ends of the coordinate range: a screen reported there
    // must not turn a layout command into a panic.
    for candidate in value.saturating_sub(1)..=value.saturating_add(1) {
        let device = (candidate as f64) * scale;
        let fraction = (device - device.round()).abs();
        // Alignment wins; the distance to the wanted coordinate breaks ties.
        let error = fraction * 1000.0 + i64::from(candidate - value).abs() as f64;
        if error < best_error {
            best_error = error;
            best = candidate;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_i32_handles_normal_and_inverted_bounds() {
        assert_eq!(clamp_i32(5, 0, 10), 5);
        assert_eq!(clamp_i32(-3, 0, 10), 0);
        assert_eq!(clamp_i32(99, 0, 10), 10);
        assert_eq!(clamp_i32(5, 20, 10), 20);
    }

    #[test]
    fn clamp_rect_origin_keeps_rect_inside_bounds() {
        let bounds = RectBounds {
            x: 0,
            y: 0,
            width: 400,
            height: 300,
        };
        assert_eq!(
            clamp_rect_origin(
                RectBounds {
                    x: 50,
                    y: 60,
                    width: 100,
                    height: 80
                },
                bounds
            ),
            (50, 60)
        );
        assert_eq!(
            clamp_rect_origin(
                RectBounds {
                    x: 350,
                    y: 260,
                    width: 100,
                    height: 80
                },
                bounds
            ),
            (300, 220)
        );
        assert_eq!(
            clamp_rect_origin(
                RectBounds {
                    x: -20,
                    y: -10,
                    width: 500,
                    height: 400
                },
                bounds
            ),
            (0, 0)
        );
    }

    #[test]
    fn scale_round_i32_handles_invalid_scales() {
        assert_eq!(scale_round_i32(100, 1.5), 150);
        assert_eq!(scale_round_i32(100, 0.0), 100);
        assert_eq!(scale_round_i32(100, f64::NAN), 100);
        assert_eq!(scale_round_i32(100, -2.0), 100);
    }

    fn bounds(x: i32, y: i32, width: i32, height: i32) -> RectBounds {
        RectBounds {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn edges_saturate_and_empty_rects_are_detected() {
        assert_eq!(right_i32(bounds(10, 20, 30, 40)), 40);
        assert_eq!(bottom_i32(bounds(10, 20, 30, 40)), 60);
        assert_eq!(right_i32(bounds(i32::MAX, 0, 10, 10)), i32::MAX);
        assert!(is_empty_rect(bounds(0, 0, 0, 10)));
        assert!(is_empty_rect(bounds(0, 0, 10, 0)));
        assert!(!is_empty_rect(bounds(0, 0, 1, 1)));
    }

    #[test]
    fn overlap_and_containment_follow_the_shared_rules() {
        let a = bounds(0, 0, 100, 100);
        let b = bounds(50, 50, 100, 100);
        assert_eq!(intersection_area(a, b), 2500);
        assert_eq!(intersection_area(a, bounds(200, 0, 10, 10)), 0);
        assert!(contains_point(a, 0, 0));
        assert!(!contains_point(a, 100, 100), "the right edge is exclusive");
        assert!(!contains_point(a, -1, 0));
        assert!(!contains_point(bounds(0, 0, 0, 10), 0, 0));
        assert_eq!(rect_center(bounds(10, 20, 30, 40)), (25, 40));
    }

    #[test]
    fn origins_are_clamped_into_the_area() {
        assert_eq!(clamp_origin_i32(10, 100, 0, 400), 10);
        assert_eq!(clamp_origin_i32(350, 100, 0, 400), 300);
        assert_eq!(clamp_origin_i32(-20, 500, 0, 400), 0);
        // A size bigger than the area leaves the origin at the leading edge.
        assert_eq!(clamp_origin_i32(50, 800, 0, 400), 0);
        // The offset never leaves the integer range.
        assert_eq!(clamp_origin_i32(100, 0, 0, i64::from(i32::MAX)), 100);
        assert_eq!(clamp_origin_in_span(10, 100, 0, 400), 10);
        assert_eq!(clamp_origin_in_span(350, 100, 0, 400), 300);
        assert_eq!(clamp_origin_in_span(-20, 500, 0, 400), 0);
        // A size bigger than the span leaves the origin at the leading edge.
        assert_eq!(clamp_origin_in_span(50, 800, 0, 400), 0);
    }

    #[test]
    fn sizes_fit_into_the_area_but_stay_positive() {
        assert_eq!(fit_size_i32(800, 1440), 800);
        assert_eq!(fit_size_i32(2000, 1440), 1440);
        assert_eq!(fit_size_i32(10, 0), 1);
        assert_eq!(fit_size_i32(-5, 100), 1);
    }

    #[test]
    fn scales_are_validated_and_guarded() {
        assert!(is_valid_scale(1.0));
        assert!(is_valid_scale(16.0));
        assert!(!is_valid_scale(0.0));
        assert!(!is_valid_scale(-1.0));
        assert!(!is_valid_scale(f64::NAN));
        assert!(!is_valid_scale(16.5));
        assert_eq!(effective_scale(1.5), 1.5);
        assert_eq!(effective_scale(0.0), 1.0);
        assert_eq!(effective_scale(f64::NAN), 1.0);
        assert_eq!(effective_scale(f64::INFINITY), 1.0);
    }

    #[test]
    fn rounding_reports_overflow() {
        assert_eq!(round_i32(10.4), Some(10));
        assert_eq!(round_i32(f64::NAN), None);
        assert_eq!(round_i32(f64::from(i32::MAX) + 1.0), None);
        assert_eq!(round_u32(10.6), Some(11));
        assert_eq!(round_u32(0.2), None);
        assert_eq!(round_u32(f64::from(u32::MAX) + 1.0), None);
    }

    #[test]
    fn coordinates_snap_to_whole_device_pixels() {
        assert_eq!(snap_to_device_pixel(11, 1.5), 10);
        assert_eq!(snap_to_device_pixel(13, 1.5), 12);
        assert_eq!(snap_to_device_pixel(3, 1.25), 4);
        assert_eq!(snap_to_device_pixel(7, 1.0), 7);
        assert_eq!(snap_to_device_pixel(i32::MAX, 2.0), i32::MAX);
    }
}
