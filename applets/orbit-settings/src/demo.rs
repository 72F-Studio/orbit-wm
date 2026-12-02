// SPDX-License-Identifier: GPL-3.0-only

//! The welcome page's moving picture of the strip: focus steps from window to
//! window and the view follows it, the way Orbit's own scrolling does. Built
//! from plain containers, so it follows the theme. Still when animations are
//! off (`effects.window_animation` set to appear at once).

use cosmic::{
    Element,
    iced::{Alignment, Border, Color, Length},
    theme,
    widget::{Space, container, row},
};

/// Logical size of the picture.
pub const VIEW_WIDTH: f32 = 420.0;
const VIEW_HEIGHT: f32 = 96.0;
const PADDING: f32 = 10.0;
const GAP: f32 = 8.0;
/// Widths of the windows on the strip, as shares of the picture.
const WIDTHS: [f32; 5] = [0.42, 0.55, 0.36, 0.6, 0.42];
/// The order focus visits the windows in, then repeats.
const ROUTE: [usize; 8] = [0, 1, 2, 3, 4, 3, 2, 1];
/// Seconds focus stays on each window, and how long the move takes.
const STEP: f32 = 1.4;
const MOVE: f32 = 0.45;

fn widths() -> [f32; 5] {
    WIDTHS.map(|w| w * (VIEW_WIDTH - PADDING * 2.0))
}

fn left(index: usize) -> f32 {
    widths().iter().take(index).map(|w| w + GAP).sum()
}

fn strip_width() -> f32 {
    left(WIDTHS.len()) - GAP
}

/// Where the view sits with `index` focused: centred on it, kept inside the
/// strip.
pub fn view_x(index: usize) -> f32 {
    let inner = VIEW_WIDTH - PADDING * 2.0;
    let centre = left(index) + widths()[index] / 2.0 - inner / 2.0;
    centre.clamp(0.0, strip_width() - inner)
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// The focused window, the one before it, and the view position at
/// `seconds` into the loop.
pub fn frame(seconds: f32) -> (usize, usize, f32) {
    let steps = seconds.max(0.0) / STEP;
    let n = steps.floor() as usize;
    let now = ROUTE[n % ROUTE.len()];
    let before = ROUTE[(n + ROUTE.len() - 1) % ROUTE.len()];
    let t = ease_out((steps.fract() * STEP) / MOVE);
    let x = view_x(before) + (view_x(now) - view_x(before)) * t;
    (now, before, x)
}

fn window<'a, M: 'a>(width: f32, focused: bool) -> Element<'a, M> {
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fixed(width.max(1.0)))
        .height(Length::Fill)
        .class(theme::Container::custom(move |t| {
            let cosmic = t.cosmic();
            let accent: Color = cosmic.accent_color().into();
            let base: Color = cosmic.primary_component_color().into();
            cosmic::iced::widget::container::Style {
                background: Some(base.into()),
                border: Border {
                    radius: cosmic.corner_radii.radius_s.into(),
                    width: if focused { 2.0 } else { 0.0 },
                    color: accent,
                },
                ..Default::default()
            }
        }))
        .into()
}

/// The picture at `seconds`. With `still`, focus rests on the second window.
pub fn view<'a, M: 'a>(seconds: f32, still: bool) -> Element<'a, M> {
    let (focused, x) = if still {
        (1, view_x(1))
    } else {
        let (now, _, x) = frame(seconds);
        (now, x)
    };
    let inner = VIEW_WIDTH - PADDING * 2.0;
    // Lay out only what's inside the picture, cutting windows at its edges.
    let mut strip = row::with_capacity(WIDTHS.len() * 2).align_y(Alignment::Center);
    let mut cursor = 0.0;
    for (index, width) in widths().iter().enumerate() {
        let a = (left(index) - x).max(0.0);
        let b = (left(index) + width - x).min(inner);
        if b - a < 1.0 {
            continue;
        }
        if a > cursor {
            strip = strip.push(
                Space::new()
                    .width(Length::Fixed(a - cursor))
                    .height(Length::Fill),
            );
        }
        strip = strip.push(window(b - a, index == focused));
        cursor = b;
    }
    container(strip.height(Length::Fill))
        .width(Length::Fixed(VIEW_WIDTH))
        .height(Length::Fixed(VIEW_HEIGHT))
        .padding(PADDING)
        .class(theme::Container::Card)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_follows_focus_and_stays_on_the_strip() {
        let inner = VIEW_WIDTH - PADDING * 2.0;
        assert_eq!(view_x(0), 0.0);
        assert_eq!(view_x(WIDTHS.len() - 1), strip_width() - inner);
        assert!(view_x(2) > view_x(1));
        // Mid-step the view sits at its target; just after a step it's
        // between the two.
        let (now, before, x) = frame(STEP * 1.0 + MOVE * 2.0);
        assert_eq!((now, before), (1, 0));
        assert!((x - view_x(1)).abs() < 0.5);
        let (_, _, x) = frame(STEP * 1.0 + MOVE * 0.2);
        assert!(x > view_x(0) && x < view_x(1));
        // The loop repeats.
        assert_eq!(frame(0.1).0, frame(STEP * ROUTE.len() as f32 + 0.1).0);
    }
}
