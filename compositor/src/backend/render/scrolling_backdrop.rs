// SPDX-License-Identifier: GPL-3.0-only

//! Orbit: blur the wallpaper and desktop icons behind a scrolling workspace.
//!
//! In Scrolling mode the strip of columns rarely covers the whole output, so
//! the desktop shows through the gaps and past the ends of the strip. A single
//! output-sized backdrop blur is drawn between the workspace's windows and the
//! bottom and background layer-shell surfaces, so those layers turn into a
//! soft wash instead of a wall of icons. Panels live on the top layer and are
//! not affected.

use std::sync::{
    Mutex, RwLock,
    atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
};

use cosmic_comp_config::TilingEngine;
use smithay::{
    backend::renderer::{ImportAll, element::Id},
    desktop::layer_map_for_output,
    output::Output,
    utils::{Logical, Rectangle},
};

use crate::{
    backend::render::{
        BackdropShader,
        element::AsGlowRenderer,
        wayland::{
            SurfaceRenderElement,
            blur_effect::{BlurElement, BlurState},
        },
    },
    shell::Workspace,
    utils::{
        geometry::{Local, RectExt, SizeExt},
        prelude::OutputExt,
    },
};

/// Follows `scrolling.backdrop_blur_strength`: an index into the blur
/// parameter table (1..=14). The default, 12, is high enough that desktop
/// icons and their labels can't be read through it.
static BACKDROP_BLUR_STRENGTH: AtomicU8 = AtomicU8::new(12);

/// Set how strongly the backdrop is blurred.
pub fn set_backdrop_blur_strength(strength: u8) {
    BACKDROP_BLUR_STRENGTH.store(strength.clamp(1, 14), Ordering::Relaxed);
}

/// Follows `scrolling.window_opacity`, stored as `f32` bits. 1.0 is opaque.
static WINDOW_OPACITY: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// Follows `scrolling.opacity_rules`: app ID and opacity, already clamped.
static OPACITY_RULES: RwLock<Vec<(String, f32)>> = RwLock::new(Vec::new());

/// Set the opacity of on-screen tiled windows on scrolling workspaces, and
/// the per-app opacities that replace it.
pub fn set_window_opacity(opacity: f32, rules: Vec<(String, f32)>) {
    WINDOW_OPACITY.store(opacity.clamp(0.3, 1.0).to_bits(), Ordering::Relaxed);
    *OPACITY_RULES.write().unwrap() = rules;
}

/// Opacity for an on-screen tiled window on a scrolling workspace. `app_id`
/// is only called when there are per-app rules, since reading it takes a lock.
pub fn window_opacity(app_id: impl FnOnce() -> String) -> f32 {
    let rules = OPACITY_RULES.read().unwrap();
    if !rules.is_empty() {
        let app_id = app_id();
        if let Some((_, opacity)) = rules
            .iter()
            .find(|(rule, _)| rule.eq_ignore_ascii_case(&app_id))
        {
            return *opacity;
        }
    }
    f32::from_bits(WINDOW_OPACITY.load(Ordering::Relaxed))
}

/// Follows the `scrolling.backdrop_blur` setting.
static BACKDROP_BLUR_ENABLED: AtomicBool = AtomicBool::new(true);

/// Turn the backdrop blur on or off for every output.
pub fn set_backdrop_blur_enabled(enabled: bool) {
    BACKDROP_BLUR_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Follows `scrolling.offscreen_opacity`, stored as `f32` bits. 1.0 is off.
static OFFSCREEN_OPACITY: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0

/// Set the opacity of windows that are partly off screen.
pub fn set_offscreen_opacity(opacity: f32) {
    OFFSCREEN_OPACITY.store(opacity.clamp(0.2, 1.0).to_bits(), Ordering::Relaxed);
}

/// Opacity for partly off-screen windows on scrolling workspaces.
pub fn offscreen_opacity() -> f32 {
    f32::from_bits(OFFSCREEN_OPACITY.load(Ordering::Relaxed))
}

/// Follows `scrolling.position_indicator`.
static POSITION_INDICATOR_ENABLED: AtomicBool = AtomicBool::new(true);

/// Turn the strip position indicator on or off.
pub fn set_position_indicator_enabled(enabled: bool) {
    POSITION_INDICATOR_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Orbit: whether the strip overview (zoomed-out view) is shown.
static STRIP_OVERVIEW: AtomicBool = AtomicBool::new(false);

/// Toggle the strip overview.
pub fn toggle_strip_overview() {
    STRIP_OVERVIEW.fetch_xor(true, Ordering::Relaxed);
}

/// Leave the strip overview, for example when focus changes.
pub fn close_strip_overview() {
    STRIP_OVERVIEW.store(false, Ordering::Relaxed);
}

/// Whether the strip overview is shown.
pub fn strip_overview_open() -> bool {
    STRIP_OVERVIEW.load(Ordering::Relaxed)
}

/// Follows `scrolling.indicator_style`, already clamped.
static INDICATOR_STYLE: std::sync::RwLock<Option<cosmic_comp_config::IndicatorStyle>> =
    std::sync::RwLock::new(None);

/// Set the position indicator's shape, size and placement.
pub fn set_indicator_style(style: cosmic_comp_config::IndicatorStyle) {
    if let Ok(mut s) = INDICATOR_STYLE.write() {
        *s = Some(style.clamped());
    }
}

fn indicator_style() -> cosmic_comp_config::IndicatorStyle {
    INDICATOR_STYLE
        .read()
        .ok()
        .and_then(|s| *s)
        .unwrap_or_default()
}

/// Follows `scrolling.focus_flash`.
static FOCUS_FLASH_ENABLED: AtomicBool = AtomicBool::new(true);
/// When the current focus flash started, if one is running.
static FOCUS_FLASH_START: std::sync::Mutex<Option<std::time::Instant>> =
    std::sync::Mutex::new(None);
const FOCUS_FLASH: std::time::Duration = std::time::Duration::from_millis(450);
/// Extra outline thickness at the start of a flash, in logical pixels.
const FOCUS_FLASH_EXTRA: f32 = 4.0;

/// Turn the focus flash on or off.
pub fn set_focus_flash_enabled(enabled: bool) {
    FOCUS_FLASH_ENABLED.store(enabled, Ordering::Relaxed);
}

/// Orbit: pulse the focused window's outline after a jump, so it is easy to
/// find on a long strip.
pub fn flash_focus() {
    if FOCUS_FLASH_ENABLED.load(Ordering::Relaxed)
        && let Ok(mut start) = FOCUS_FLASH_START.lock()
    {
        *start = Some(std::time::Instant::now());
    }
}

/// Extra outline thickness right now: starts at `FOCUS_FLASH_EXTRA` and eases
/// out to 0.
pub fn focus_flash_extra() -> u8 {
    let Some(start) = FOCUS_FLASH_START.lock().ok().and_then(|s| *s) else {
        return 0;
    };
    flash_extra_at(start.elapsed())
}

fn flash_extra_at(elapsed: std::time::Duration) -> u8 {
    let t = elapsed.as_secs_f32() / FOCUS_FLASH.as_secs_f32();
    if t >= 1.0 {
        return 0;
    }
    // Ease-out cubic, mirrored: strongest at the start.
    let remaining = 1.0 - t;
    (FOCUS_FLASH_EXTRA * remaining * remaining * remaining).round() as u8
}

/// Whether a focus flash is still running, so frames keep coming.
pub fn focus_flash_going() -> bool {
    FOCUS_FLASH_START
        .lock()
        .ok()
        .and_then(|s| *s)
        .is_some_and(|start| start.elapsed() < FOCUS_FLASH)
}

/// Whether the strip position indicator should be drawn.
pub fn position_indicator_enabled() -> bool {
    POSITION_INDICATOR_ENABLED.load(Ordering::Relaxed)
}

/// Whether `workspace` should get the backdrop blur: tiling is on, it uses the
/// Scrolling engine, it has at least one tiled window, and nothing is
/// fullscreen (the lower layers aren't drawn then anyway).
pub fn wants_backdrop_blur(workspace: &Workspace) -> bool {
    BACKDROP_BLUR_ENABLED.load(Ordering::Relaxed)
        && crate::backend::render::effects::backdrop_blur_allowed()
        && workspace.tiling_enabled
        && workspace.tiling_layer.mode() == TilingEngine::Scrolling
        && workspace.fullscreen_surfaces.is_empty()
        && workspace.tiling_layer.mapped().next().is_some()
}

/// Builds the output-sized backdrop blur for `workspace`, or `None` when the
/// workspace doesn't want one.
pub fn backdrop_blur_element<R>(
    renderer: &mut R,
    output: &Output,
    workspace: &Workspace,
) -> Option<SurfaceRenderElement<R>>
where
    R: AsGlowRenderer + ImportAll,
    R::TextureId: Send + 'static,
{
    if !wants_backdrop_blur(workspace) {
        return None;
    }

    let size = output.geometry().size.as_logical().to_f64();
    let geometry = Rectangle::<f64, Logical>::from_size(size);
    let scale = output.current_scale().fractional_scale();

    let state = output
        .user_data()
        .get_or_insert_threadsafe(|| ScrollingBackdropBlur(Mutex::new(BlurState::default())));
    let mut state = state.0.lock().unwrap();

    match BlurElement::from_state(
        renderer,
        &mut state,
        geometry,
        scale,
        [0; 4],
        BACKDROP_BLUR_STRENGTH.load(Ordering::Relaxed) as usize,
        false,
    ) {
        Ok(elem) => elem.map(SurfaceRenderElement::from),
        Err(err) => {
            tracing::warn!(?err, "Failed to build the scrolling backdrop blur");
            None
        }
    }
}

/// Per-output blur cache, kept in the output's user data so the blurred
/// texture is reused between frames.
struct ScrollingBackdropBlur(Mutex<BlurState>);

/// Element ids for the indicator, kept per output so damage tracking works.
struct IndicatorIds {
    track: Id,
    thumb: Id,
}

/// Side margin kept even when the track is set to the full width.
const INDICATOR_MARGIN: i32 = 8;
const INDICATOR_MIN_THUMB: i32 = 24;

/// Where the indicator's track and thumb go, in output-local coordinates.
/// `zone` is the usable area; the bar sits `style.offset` above its bottom
/// edge, centred, `style.width` of it wide.
pub fn indicator_geometry(
    zone: Rectangle<i32, Local>,
    viewport_x: f64,
    viewport_width: i32,
    strip_width: f64,
    style: &cosmic_comp_config::IndicatorStyle,
) -> Option<(Rectangle<i32, Local>, Rectangle<i32, Local>)> {
    let height = style.height as i32;
    let full = zone.size.w - 2 * INDICATOR_MARGIN;
    let track_width = ((full as f64 * style.width).round() as i32).min(full);
    if track_width <= INDICATOR_MIN_THUMB || strip_width <= viewport_width as f64 {
        return None;
    }
    let y = zone.loc.y + zone.size.h - style.offset as i32 - height;
    let x = zone.loc.x + (zone.size.w - track_width) / 2;
    let track = Rectangle::new((x, y).into(), (track_width, height).into());
    let scale = track_width as f64 / strip_width;
    let thumb_width =
        ((viewport_width as f64 * scale).round() as i32).clamp(INDICATOR_MIN_THUMB, track_width);
    let thumb_x =
        ((viewport_x.max(0.0) * scale).round() as i32).clamp(0, track_width - thumb_width);
    let thumb = Rectangle::new(
        (track.loc.x + thumb_x, y).into(),
        (thumb_width, height).into(),
    );
    Some((track, thumb))
}

/// Orbit: PaperWM-style bar marking which part of the strip is on screen.
/// Drawn only while the strip is wider than the screen.
pub fn position_indicator_elements(
    renderer: &impl AsGlowRenderer,
    output: &Output,
    workspace: &Workspace,
    accent: [f32; 3],
) -> Vec<smithay::backend::renderer::gles::element::PixelShaderElement> {
    if !position_indicator_enabled()
        || !workspace.tiling_enabled
        || !workspace.fullscreen_surfaces.is_empty()
    {
        return Vec::new();
    }
    let Some((viewport_x, viewport_width, strip_width)) =
        workspace.tiling_layer.scrolling_strip_metrics()
    else {
        return Vec::new();
    };
    let zone = layer_map_for_output(output).non_exclusive_zone().as_local();
    let style = indicator_style();
    let Some((track, thumb)) =
        indicator_geometry(zone, viewport_x, viewport_width, strip_width, &style)
    else {
        return Vec::new();
    };
    let ids = output
        .user_data()
        .get_or_insert_threadsafe(|| IndicatorIds {
            track: Id::new(),
            thumb: Id::new(),
        });
    let radius = match style.shape {
        cosmic_comp_config::IndicatorShape::Pill => style.height as f32 / 2.0,
        cosmic_comp_config::IndicatorShape::Square => 0.0,
    };
    let mut elements = vec![BackdropShader::element(
        renderer,
        ids.thumb.clone(),
        thumb,
        radius,
        0.9,
        accent,
    )];
    if style.track {
        elements.push(BackdropShader::element(
            renderer,
            ids.track.clone(),
            track,
            radius,
            0.25,
            [0.5, 0.5, 0.5],
        ));
    }
    elements
}

const OVERVIEW_MARGIN: f64 = 48.0;

/// Orbit: how to draw the strip overview. Returns the point to scale around
/// (output-local, logical) and the scale, so that the strip's start lands
/// `OVERVIEW_MARGIN` from the usable area's left edge, its end the same
/// distance from the right, and windows stay vertically centred. `None` when
/// the strip already fits.
pub fn overview_transform(
    zone: Rectangle<i32, Local>,
    viewport_x: f64,
    strip_width: f64,
) -> Option<(f64, f64, f64)> {
    let available = zone.size.w as f64 - 2.0 * OVERVIEW_MARGIN;
    if available <= 0.0 || strip_width <= available {
        return None;
    }
    let k = available / strip_width;
    // Strip x `X` is drawn at local `zone.x + X - viewport_x`; scaling by `k`
    // around `p` maps it to `p (1 - k) + k x`, which must equal
    // `zone.x + margin + k X`.
    let px = zone.loc.x as f64 + (OVERVIEW_MARGIN + k * viewport_x) / (1.0 - k);
    let py = zone.loc.y as f64 + zone.size.h as f64 / 2.0;
    Some((px, py, k))
}

/// Orbit: undo `overview_transform` for a point on screen, giving where that
/// point is in the unzoomed layout (output-local, logical).
pub fn overview_point_to_layout(
    point: (f64, f64),
    zone: Rectangle<i32, Local>,
    viewport_x: f64,
    strip_width: f64,
) -> Option<(f64, f64)> {
    let (px, py, k) = overview_transform(zone, viewport_x, strip_width)?;
    Some((px + (point.0 - px) / k, py + (point.1 - py) / k))
}

/// Button whose release should be swallowed because its press closed the
/// overview. `u32::MAX` means none.
static SWALLOWED_RELEASE: AtomicU32 = AtomicU32::new(u32::MAX);

/// Remember that the release of `button` belongs to an overview click.
pub fn swallow_release_of(button: u32) {
    SWALLOWED_RELEASE.store(button, Ordering::Relaxed);
}

/// True once, for the release that matches an overview click.
pub fn take_swallowed_release(button: u32) -> bool {
    SWALLOWED_RELEASE
        .compare_exchange(button, u32::MAX, Ordering::Relaxed, Ordering::Relaxed)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone() -> Rectangle<i32, Local> {
        Rectangle::new((0, 0).into(), (1_016, 800).into())
    }

    #[test]
    fn indicator_thumb_tracks_the_viewport() {
        // Track is 1000 wide. A 2000-wide strip with a 1000-wide viewport at
        // 500 gives a 500-wide thumb starting 250 in.
        let (track, thumb) =
            indicator_geometry(zone(), 500.0, 1_000, 2_000.0, &Default::default()).unwrap();
        assert_eq!(track.size.w, 1_000);
        assert_eq!(thumb.size.w, 500);
        assert_eq!(thumb.loc.x - track.loc.x, 250);
        assert_eq!(thumb.loc.y, 800 - 8 - 4);
    }

    #[test]
    fn indicator_is_hidden_when_the_strip_fits() {
        assert!(indicator_geometry(zone(), 0.0, 1_000, 900.0, &Default::default()).is_none());
    }

    #[test]
    fn indicator_thumb_stays_inside_the_track() {
        let (track, thumb) =
            indicator_geometry(zone(), 99_000.0, 1_000, 100_000.0, &Default::default()).unwrap();
        assert!(thumb.size.w >= INDICATOR_MIN_THUMB);
        assert!(thumb.loc.x + thumb.size.w <= track.loc.x + track.size.w);
        let (_, thumb) =
            indicator_geometry(zone(), -300.0, 1_000, 2_000.0, &Default::default()).unwrap();
        assert_eq!(thumb.loc.x, INDICATOR_MARGIN);
    }

    #[test]
    fn overview_maps_the_strip_into_the_margins() {
        let zone = Rectangle::new((0, 0).into(), (1_096, 800).into());
        let (px, py, k) = overview_transform(zone, 1_500.0, 4_000.0).unwrap();
        assert!((k - 0.25).abs() < 1e-9);
        let map = |x: f64| px * (1.0 - k) + k * x;
        // Strip start (local x = -1500) and end (local x = 2500).
        assert!((map(-1_500.0) - OVERVIEW_MARGIN).abs() < 1e-6);
        assert!((map(2_500.0) - (1_096.0 - OVERVIEW_MARGIN)).abs() < 1e-6);
        assert_eq!(py, 400.0);
        assert!(overview_transform(zone, 0.0, 900.0).is_none());
    }

    #[test]
    fn overview_clicks_map_back_to_layout_positions() {
        let zone = Rectangle::new((0, 0).into(), (1_096, 800).into());
        let (px, py, k) = overview_transform(zone, 1_500.0, 4_000.0).unwrap();
        for (x, y) in [(-1_500.0, 100.0), (0.0, 400.0), (2_400.0, 700.0)] {
            let screen = (px * (1.0 - k) + k * x, py * (1.0 - k) + k * y);
            let (bx, by) = overview_point_to_layout(screen, zone, 1_500.0, 4_000.0).unwrap();
            assert!((bx - x).abs() < 1e-6 && (by - y).abs() < 1e-6);
        }
    }

    #[test]
    fn only_the_matching_release_is_swallowed() {
        swallow_release_of(272);
        assert!(!take_swallowed_release(273));
        assert!(take_swallowed_release(272));
        assert!(!take_swallowed_release(272));
    }

    #[test]
    fn indicator_style_sets_size_and_centres_the_track() {
        let style = cosmic_comp_config::IndicatorStyle {
            height: 10,
            width: 0.5,
            offset: 20,
            ..Default::default()
        };
        let (track, thumb) = indicator_geometry(zone(), 0.0, 1_000, 2_000.0, &style).unwrap();
        assert_eq!(track.size.h, 10);
        assert_eq!(thumb.size.h, 10);
        assert_eq!(track.size.w, 500);
        assert_eq!(track.loc.x, (1_016 - 500) / 2);
        assert_eq!(track.loc.y, 800 - 20 - 10);
    }

    #[test]
    fn focus_flash_fades_out() {
        use std::time::Duration;
        assert_eq!(flash_extra_at(Duration::ZERO), 4);
        assert!(flash_extra_at(Duration::from_millis(100)) < 4);
        assert_eq!(flash_extra_at(Duration::from_millis(450)), 0);
        assert_eq!(flash_extra_at(Duration::from_secs(5)), 0);
    }
}
