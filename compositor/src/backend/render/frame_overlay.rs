// SPDX-License-Identifier: GPL-3.0-only

//! Orbit: the frame pacing overlay (`effects.frame_overlay`). A strip of bars
//! in the top left of each output, one per presented frame, as tall as the
//! time since the frame before. Green frames made the refresh deadline, amber
//! ones were late by up to one refresh, red ones dropped more. A line marks
//! one refresh. Gaps longer than `IDLE_GAP` refreshes are idle time, not
//! stutter, and are left out.

use std::time::Duration;

use smithay::{
    backend::renderer::{
        element::{Id, Kind, solid::SolidColorRenderElement},
        utils::CommitCounter,
    },
    utils::{Monotonic, Physical, Point, Rectangle, Size, Time},
};

/// How many frames the strip shows.
pub const FRAMES: usize = 120;
/// Gaps this many refreshes long or longer are idle time.
const IDLE_GAP: f64 = 4.0;
/// Logical sizes.
const BAR_WIDTH: f64 = 3.0;
const BAR_GAP: f64 = 1.0;
/// Height of one refresh.
const REFRESH_HEIGHT: f64 = 24.0;
/// Bars are cut off at this many refreshes.
const MAX_RATIO: f64 = 3.0;
const MARGIN: f64 = 12.0;
const PADDING: f64 = 6.0;

const BACKGROUND: [f32; 4] = [0.0, 0.0, 0.0, 0.55];
const ON_TIME: [f32; 4] = [0.30, 0.85, 0.45, 1.0];
const LATE: [f32; 4] = [0.98, 0.72, 0.20, 1.0];
const DROPPED: [f32; 4] = [0.95, 0.30, 0.30, 1.0];
const REFRESH_LINE: [f32; 4] = [1.0, 1.0, 1.0, 0.45];

/// Frame intervals as multiples of `refresh`, oldest first. `None` marks an
/// idle gap. At most `FRAMES` entries.
pub fn ratios(presented: &[Time<Monotonic>], refresh: Duration) -> Vec<Option<f64>> {
    if refresh.is_zero() {
        return Vec::new();
    }
    let refresh = refresh.as_secs_f64();
    let mut out = presented
        .windows(2)
        .map(|pair| {
            let ratio = Time::elapsed(&pair[0], pair[1]).as_secs_f64() / refresh;
            (ratio < IDLE_GAP).then_some(ratio)
        })
        .collect::<Vec<_>>();
    if out.len() > FRAMES {
        out.drain(..out.len() - FRAMES);
    }
    out
}

fn colour(ratio: f64) -> [f32; 4] {
    // A little slack for clock jitter.
    if ratio <= 1.25 {
        ON_TIME
    } else if ratio <= 2.25 {
        LATE
    } else {
        DROPPED
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64, scale: f64) -> Rectangle<i32, Physical> {
    Rectangle::new(
        Point::from(((x * scale).round() as i32, (y * scale).round() as i32)),
        Size::from((
            ((w * scale).round() as i32).max(1),
            ((h * scale).round() as i32).max(1),
        )),
    )
}

/// The overlay's shapes for an output at `scale`, front first.
pub fn elements(ratios: &[Option<f64>], scale: f64) -> Vec<SolidColorRenderElement> {
    let solid = |geo, colour: [f32; 4]| {
        SolidColorRenderElement::new(
            Id::new(),
            geo,
            CommitCounter::default(),
            colour,
            Kind::Unspecified,
        )
    };
    let width = PADDING * 2.0 + FRAMES as f64 * (BAR_WIDTH + BAR_GAP);
    let height = PADDING * 2.0 + REFRESH_HEIGHT * MAX_RATIO;
    let base = MARGIN + PADDING + REFRESH_HEIGHT * MAX_RATIO;

    let mut out = Vec::with_capacity(ratios.len() + 2);
    out.push(solid(
        rect(
            MARGIN + PADDING,
            base - REFRESH_HEIGHT,
            width - PADDING * 2.0,
            1.0,
            scale,
        ),
        REFRESH_LINE,
    ));
    // Newest frames sit at the right edge.
    let offset = FRAMES - ratios.len().min(FRAMES);
    for (index, ratio) in ratios.iter().enumerate() {
        let Some(ratio) = ratio else { continue };
        let h = ratio.min(MAX_RATIO) * REFRESH_HEIGHT;
        let x = MARGIN + PADDING + (offset + index) as f64 * (BAR_WIDTH + BAR_GAP);
        out.push(solid(
            rect(x, base - h, BAR_WIDTH, h, scale),
            colour(*ratio),
        ));
    }
    out.push(solid(
        rect(MARGIN, MARGIN, width, height, scale),
        BACKGROUND,
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: &[u64]) -> Vec<Time<Monotonic>> {
        ms.iter()
            .map(|ms| Time::from(Duration::from_millis(*ms)))
            .collect()
    }

    #[test]
    fn intervals_skip_idle_gaps() {
        let refresh = Duration::from_millis(10);
        let r = ratios(&at(&[0, 10, 30, 1000, 1010]), refresh);
        assert_eq!(r.len(), 4);
        assert!((r[0].unwrap() - 1.0).abs() < 1e-9);
        assert!((r[1].unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(r[2], None);
        assert_eq!(colour(1.0), ON_TIME);
        assert_eq!(colour(2.0), LATE);
        assert_eq!(colour(3.0), DROPPED);
        assert!(ratios(&at(&[0, 10]), Duration::ZERO).is_empty());
    }

    #[test]
    fn strip_keeps_the_newest_frames() {
        let times: Vec<u64> = (0..300).map(|i| i * 10).collect();
        let r = ratios(&at(&times), Duration::from_millis(10));
        assert_eq!(r.len(), FRAMES);
        // One line, every bar, one background.
        assert_eq!(elements(&r, 1.0).len(), FRAMES + 2);
    }
}
