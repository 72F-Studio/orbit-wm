// SPDX-License-Identifier: GPL-3.0-only

//! Orbit: push the pointer into a screen corner to open the strip overview.
//! It fires once per visit; the pointer has to leave the corner before it can
//! fire again.

use cosmic_comp_config::HotCorner;
use smithay::utils::{Point, Rectangle};
use std::sync::{
    RwLock,
    atomic::{AtomicBool, Ordering},
};

use crate::utils::prelude::Global;

/// How close to the corner counts as in it, in logical pixels.
const TRIGGER: f64 = 2.0;
/// How far the pointer must move away before the corner re-arms.
const REARM: f64 = 24.0;

static CORNER: RwLock<HotCorner> = RwLock::new(HotCorner::Off);
static ARMED: AtomicBool = AtomicBool::new(true);

/// Follows `scrolling.hot_corner`.
pub fn set_hot_corner(corner: HotCorner) {
    if let Ok(mut c) = CORNER.write() {
        *c = corner;
    }
}

/// True once when the pointer enters the configured corner of `output`.
pub fn entered(output: Rectangle<i32, Global>, position: Point<f64, Global>) -> bool {
    let corner = CORNER.read().map(|c| *c).unwrap_or(HotCorner::Off);
    let Some(distance) = distance_to(corner, output, position) else {
        return false;
    };
    if distance <= TRIGGER {
        ARMED.swap(false, Ordering::Relaxed)
    } else {
        if distance >= REARM {
            ARMED.store(true, Ordering::Relaxed);
        }
        false
    }
}

/// Distance from `position` to `corner` of `output`, or `None` when off.
fn distance_to(
    corner: HotCorner,
    output: Rectangle<i32, Global>,
    position: Point<f64, Global>,
) -> Option<f64> {
    let g = output.to_f64();
    let (left, top) = (g.loc.x, g.loc.y);
    // The pointer is clamped just inside the last pixel.
    let (right, bottom) = (g.loc.x + g.size.w - 1.0, g.loc.y + g.size.h - 1.0);
    let (cx, cy) = match corner {
        HotCorner::Off => return None,
        HotCorner::TopLeft => (left, top),
        HotCorner::TopRight => (right, top),
        HotCorner::BottomLeft => (left, bottom),
        HotCorner::BottomRight => (right, bottom),
    };
    Some((position.x - cx).abs().max((position.y - cy).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_measured_from_the_last_pixel() {
        let out = Rectangle::new((100, 0).into(), (1920, 1080).into());
        let d = |c, x, y| distance_to(c, out, Point::from((x, y)));
        assert_eq!(d(HotCorner::Off, 100.0, 0.0), None);
        assert_eq!(d(HotCorner::TopLeft, 100.0, 0.0), Some(0.0));
        assert_eq!(d(HotCorner::TopRight, 2019.0, 0.0), Some(0.0));
        assert_eq!(d(HotCorner::BottomLeft, 110.0, 1075.0), Some(10.0));
        assert_eq!(d(HotCorner::BottomRight, 2019.0, 1079.0), Some(0.0));
    }
}
