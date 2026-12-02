// SPDX-License-Identifier: GPL-3.0-only

//! Orbit: the window close animation (`effects.close_animation`).
//!
//! A closing window's buffers and textures are dropped as soon as its surface
//! goes, so there is nothing left to animate. Right before that happens the
//! window is rendered off screen once, title bar, corners and shadow included,
//! and the picture is faded out where the window was.
//!
//! The picture is kept in memory rather than as a texture, because every
//! output renders on its own thread with its own GL context.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::Context;
use cosmic_comp_config::WindowAnimation;
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            ExportMem, ImportAll, ImportMem, Offscreen, Renderer,
            damage::OutputDamageTracker,
            element::{
                Element, Kind, RenderElement,
                memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
                utils::{Relocate, RelocateRenderElement, RescaleRenderElement},
            },
            gles::GlesRenderbuffer,
            utils::with_renderer_surface_state,
        },
    },
    desktop::space::SpaceElement,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Physical, Point, Rectangle, Scale, Size, Transform},
    wayland::seat::WaylandFocus,
};
use tracing::{debug, warn};

use crate::{
    backend::render::{RendererRef, effects, element::AsGlowRenderer},
    shell::{
        Shell,
        element::{CosmicMapped, CosmicMappedRenderElement, CosmicSurface},
    },
    state::{State, advertised_node_for_surface},
    utils::prelude::*,
};

/// How long a window takes to go, before the animation speed.
const CLOSE_DURATION: Duration = Duration::from_millis(200);
/// The size a closing window shrinks to.
const END_SCALE: f64 = 0.92;
/// Pictures larger than this in either direction aren't taken.
const MAX_SIZE: i32 = 8192;

/// A picture of a window, taken at its output's scale.
#[derive(Debug, Clone)]
struct Snapshot {
    buffer: MemoryRenderBuffer,
    size: Size<i32, Physical>,
    /// From the window's top left to the picture's, which includes shadows.
    offset: Point<i32, Physical>,
}

/// Kept on the surface between taking the picture and the window closing.
#[derive(Default)]
struct ClosingState {
    snapshot: Mutex<Option<Snapshot>>,
    closed: AtomicBool,
}

fn closing_state(surface: &CosmicSurface) -> &ClosingState {
    surface
        .user_data()
        .get_or_insert_threadsafe(ClosingState::default)
}

/// Whether `mapped` has been handed over to its close animation (or to
/// closing at once), so the layouts shouldn't fade out what's left of it.
pub fn is_closed(mapped: &CosmicMapped) -> bool {
    closing_state(&mapped.active_window())
        .closed
        .load(Ordering::Relaxed)
}

/// A window that can be shown again after closing (X11) starts afresh.
pub fn reset(surface: &CosmicSurface) {
    let state = closing_state(surface);
    state.closed.store(false, Ordering::Relaxed);
    state.snapshot.lock().unwrap().take();
}

/// A window on its way out, drawn by the layer it was on.
#[derive(Debug, Clone)]
pub struct ClosingWindow {
    snapshot: Snapshot,
    geometry: Rectangle<i32, Local>,
    alpha: f32,
    style: WindowAnimation,
    start: Instant,
    duration: Duration,
}

/// Size and opacity of a closing window, `t` from 0 to 1 through.
fn frame(style: WindowAnimation, t: f32) -> (f64, f32) {
    let t = t.clamp(0.0, 1.0);
    // Ease out, so the window reacts at once.
    let eased = 1.0 - (1.0 - t).powi(3);
    let scale = match style {
        WindowAnimation::Pop => 1.0 - (1.0 - END_SCALE) * eased as f64,
        WindowAnimation::Fade | WindowAnimation::Off => 1.0,
    };
    (scale, 1.0 - eased)
}

impl ClosingWindow {
    pub fn finished(&self) -> bool {
        self.start.elapsed() >= self.duration
    }

    pub fn render<R>(
        &self,
        renderer: &mut R,
        output_scale: f64,
        alpha: f32,
    ) -> Option<CosmicMappedRenderElement<R>>
    where
        R: AsGlowRenderer + ImportMem,
        R::TextureId: Send + Clone + 'static,
    {
        let t = self.start.elapsed().as_secs_f32() / self.duration.as_secs_f32().max(0.001);
        let (shrink, fade) = frame(self.style, t);
        let alpha = alpha * self.alpha * fade;
        if alpha <= 0.0 {
            return None;
        }

        let window: Rectangle<i32, Physical> = self
            .geometry
            .as_logical()
            .to_physical_precise_round(output_scale);
        let centre = window.loc.to_f64()
            + Point::from((window.size.w as f64 / 2.0, window.size.h as f64 / 2.0));
        let location = (window.loc + self.snapshot.offset).to_f64();
        // Towards the window's centre, not the picture's: a shadow is
        // heavier at the bottom.
        let location = centre + (location - centre).upscale(shrink);

        let elem = MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            location,
            &self.snapshot.buffer,
            Some(alpha),
            None,
            None,
            Kind::Unspecified,
        )
        .inspect_err(|_| warn!("Failed to import a closing window's picture"))
        .ok()?;
        // The buffer's pixels are already the output's, so undo the output
        // scale.
        Some(CosmicMappedRenderElement::Closing(
            RescaleRenderElement::from_element(
                elem,
                location.to_i32_round(),
                shrink / output_scale,
            ),
        ))
    }
}

/// Take the picture of the window `surface` belongs to, if it's on screen,
/// still has contents and close animations are on. Call before its buffer
/// goes; calling it again replaces the picture.
pub fn capture<S>(state: &mut State, surface: &S)
where
    CosmicSurface: PartialEq<S>,
{
    if effects::config().close_animation == WindowAnimation::Off {
        return;
    }
    let Some((mapped, geometry, scale)) = state.common.shell.read().closing_target(surface) else {
        return;
    };
    let window = mapped.active_window();
    let Some(wl_surface) = window.wl_surface().map(|s| s.into_owned()) else {
        return;
    };
    if !has_buffer(&wl_surface) {
        return;
    }

    let started = Instant::now();
    let res = state
        .backend
        .offscreen_renderer(|kms| {
            advertised_node_for_surface(&wl_surface, &state.common.display_handle)
                .or(*kms.primary_node.read().unwrap())
        })
        .with_context(|| "Failed to get a renderer")
        .and_then(|renderer| match renderer {
            RendererRef::Glow(renderer) => take_picture(renderer, &mapped, geometry, scale),
            RendererRef::GlMulti(mut renderer) => {
                take_picture(&mut renderer, &mapped, geometry, scale)
            }
        });
    match res {
        Ok(snapshot) => {
            debug!(size = ?snapshot.size, took = ?started.elapsed(), "Captured a closing window");
            *closing_state(&window).snapshot.lock().unwrap() = Some(snapshot);
        }
        // The window then goes without an animation.
        Err(err) => warn!(?err, "Failed to capture a closing window"),
    }
}

pub fn has_buffer(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |state| state.buffer().is_some()).unwrap_or(false)
}

fn take_picture<R>(
    renderer: &mut R,
    mapped: &CosmicMapped,
    geometry: Rectangle<i32, Local>,
    output_scale: f64,
) -> anyhow::Result<Snapshot>
where
    R: Renderer + ImportAll + ImportMem + Offscreen<GlesRenderbuffer> + ExportMem + AsGlowRenderer,
    R::TextureId: Send + Clone + 'static,
    R::Error: Send + Sync + 'static,
    CosmicMappedRenderElement<R>: RenderElement<R>,
{
    let scale = Scale::from(output_scale);
    let window: Rectangle<i32, Physical> =
        SpaceElement::geometry(mapped).to_physical_precise_round(scale);
    // Puts the window's own top left at the origin.
    let location = Point::<i32, Physical>::from((0, 0)) - window.loc;
    let max_size = Some(geometry.size.as_logical());

    let mut elements = Vec::new();
    let mut below = Vec::new();
    mapped.push_render_elements(
        renderer,
        location,
        max_size,
        scale,
        1.0,
        None,
        None,
        &mut |elem| elements.push(elem),
        &mut |elem| below.push(elem),
    );
    elements.extend(
        mapped.shadow_render_element_for_closing(renderer, location, max_size, scale, 1.0, 1.0),
    );
    elements.append(&mut below);
    // Blur and glass show what's behind the window. Off screen that's
    // nothing.
    elements.retain(|elem| !elem.is_framebuffer_effect());

    let bounds = elements
        .iter()
        .map(|elem| elem.geometry(scale))
        .filter(|geo| !geo.is_empty())
        .reduce(|a, b| a.merge(b))
        .context("Nothing to draw")?;
    anyhow::ensure!(
        bounds.size.w <= MAX_SIZE && bounds.size.h <= MAX_SIZE,
        "Too large: {:?}",
        bounds.size
    );

    let elements = elements
        .into_iter()
        .map(|elem| {
            RelocateRenderElement::from_element(
                elem,
                Point::<i32, Physical>::from((0, 0)) - bounds.loc,
                Relocate::Relative,
            )
        })
        .collect::<Vec<_>>();

    let format = Fourcc::Abgr8888;
    let buffer_size = bounds.size.to_logical(1).to_buffer(1, Transform::Normal);
    let mut target = Offscreen::<GlesRenderbuffer>::create_buffer(renderer, format, buffer_size)?;
    let mut fb = renderer.bind(&mut target)?;
    OutputDamageTracker::new(bounds.size, output_scale, Transform::Normal)
        .render_output(renderer, &mut fb, 0, &elements, [0.0; 4])
        .map_err(|err| match err {
            smithay::backend::renderer::damage::Error::Rendering(err) => err,
            smithay::backend::renderer::damage::Error::OutputNoMode(_) => unreachable!(),
        })?;
    let mapping = renderer.copy_framebuffer(&fb, Rectangle::from_size(buffer_size), format)?;
    let pixels = renderer.map_texture(&mapping)?;

    Ok(Snapshot {
        buffer: MemoryRenderBuffer::from_slice(
            pixels,
            format,
            buffer_size,
            1,
            Transform::Normal,
            None,
        ),
        size: bounds.size,
        offset: bounds.loc,
    })
}

impl Shell {
    /// The window `surface` is the only surface of, where it is and its
    /// output's scale, if it's on a workspace that's showing. Windows in a
    /// stack don't count: the stack stays.
    fn closing_target<S>(&self, surface: &S) -> Option<(CosmicMapped, Rectangle<i32, Local>, f64)>
    where
        CosmicSurface: PartialEq<S>,
    {
        let matches = |mapped: &CosmicMapped| {
            !mapped.is_stack() && mapped.windows().any(|(s, _)| &s == surface)
        };
        self.workspaces.sets.iter().find_map(|(output, set)| {
            let scale = output.current_scale().fractional_scale();
            let workspace = set.workspaces.get(set.active)?;
            let on_layer = |layer: &crate::shell::layout::floating::FloatingLayout| {
                let mapped = layer.mapped().find(|m| matches(m))?.clone();
                let geometry = layer.element_geometry(&mapped)?;
                Some((mapped, geometry))
            };
            on_layer(&set.sticky_layer)
                .or_else(|| on_layer(&workspace.floating_layer))
                .or_else(|| {
                    workspace
                        .tiling_layer
                        .mapped()
                        .find(|(m, _)| matches(m))
                        .map(|(m, geometry)| (m.clone(), geometry))
                })
                .map(|(mapped, geometry)| (mapped, geometry, scale))
        })
    }

    /// Start the close animation for a window that is about to be unmapped
    /// for good. Without a picture the window goes as it always has.
    pub fn start_closing<S>(&mut self, surface: &S)
    where
        CosmicSurface: PartialEq<S>,
    {
        let Some((mapped, geometry, _)) = self.closing_target(surface) else {
            return;
        };
        let style = effects::config().close_animation;
        let window = mapped.active_window();
        let state = closing_state(&window);
        let snapshot = state.snapshot.lock().unwrap().take();
        if style == WindowAnimation::Off {
            state.closed.store(true, Ordering::Relaxed);
            return;
        }
        let Some(snapshot) = snapshot else {
            return;
        };
        state.closed.store(true, Ordering::Relaxed);

        let mut closing = ClosingWindow {
            snapshot,
            geometry,
            alpha: 1.0,
            style,
            start: Instant::now(),
            duration: effects::scale_duration(CLOSE_DURATION),
        };
        for set in self.workspaces.sets.values_mut() {
            if set.sticky_layer.mapped().any(|m| m == &mapped) {
                set.sticky_layer.push_closing(closing);
                return;
            }
            let active = set.active;
            let Some(workspace) = set.workspaces.get_mut(active) else {
                continue;
            };
            if workspace.floating_layer.mapped().any(|m| m == &mapped) {
                workspace.floating_layer.push_closing(closing);
                return;
            }
            if workspace.tiling_layer.mapped().any(|(m, _)| m == &mapped) {
                closing.alpha = workspace.tiling_layer.window_alpha(&mapped, &geometry);
                workspace.tiling_layer.push_closing(closing);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_windows_fade_and_shrink() {
        assert_eq!(frame(WindowAnimation::Pop, 0.0), (1.0, 1.0));
        let (scale, alpha) = frame(WindowAnimation::Pop, 1.0);
        assert!((scale - END_SCALE).abs() < 1e-9);
        assert_eq!(alpha, 0.0);
        assert_eq!(frame(WindowAnimation::Fade, 0.5).0, 1.0);
        // Late frames never bring the window back.
        assert_eq!(frame(WindowAnimation::Pop, 4.0).1, 0.0);
        let mut last = 1.1;
        for i in 0..=10 {
            let (_, alpha) = frame(WindowAnimation::Fade, i as f32 / 10.0);
            assert!(alpha < last);
            last = alpha;
        }
    }
}
