// SPDX-License-Identifier: MPL-2.0

//! Orbit: live wallpapers.
//!
//! A live wallpaper is a GPU subsurface placed above the static wallpaper
//! cosmic-bg draws on each display. The static image stays underneath, so it
//! shows while a shader starts, when it fails, and as the backdrop when live
//! playback is switched off. Frames are paced by the compositor's frame
//! callbacks and capped at the configured rate. A display the compositor
//! doesn't show gets no callbacks, so its wallpaper stops drawing.

pub mod config;
pub mod gl;
pub mod power;
pub mod toplevels;

use crate::CosmicBg;
use config::{LiveConfig, LiveError, LiveSource};
use khronos_egl as egl;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::client::Proxy;
use sctk::reexports::client::protocol::wl_output::WlOutput;
use sctk::reexports::client::protocol::wl_subsurface::WlSubsurface;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wayland_egl::WlEglSurface;

#[derive(Debug, Default)]
pub struct Live {
    pub config: LiveConfig,
    gl: Option<gl::Gl>,
    /// Set after EGL failed once, so it isn't retried every frame.
    gl_failed: bool,
    program: Option<gl::Program>,
    /// The shader the program was built from.
    program_source: Option<LiveSource>,
    surfaces: Vec<LiveSurface>,
    started: Option<Instant>,
    last_frame: Option<Instant>,
    frame: i32,
    ticking: bool,
    power: power::Power,
    /// Outputs with a fullscreen window, from the compositor.
    pub fullscreen_outputs: Vec<WlOutput>,
}

struct LiveSurface {
    output: WlOutput,
    parent: WlSurface,
    surface: WlSurface,
    subsurface: WlSubsurface,
    viewport: WpViewport,
    egl_window: WlEglSurface,
    egl_surface: egl::Surface,
    logical: (u32, u32),
    buffer: (i32, i32),
    /// A frame callback is outstanding: the compositor hasn't shown the last
    /// frame yet.
    waiting: bool,
}

impl std::fmt::Debug for LiveSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveSurface")
            .field("output", &self.output.id())
            .field("logical", &self.logical)
            .field("buffer", &self.buffer)
            .finish_non_exhaustive()
    }
}

/// Buffer size for a display: its pixels times the render scale.
fn buffer_size(logical: (u32, u32), scale_120: u32, render_scale: f32) -> (i32, i32) {
    let factor = f64::from(scale_120) / 120.0 * f64::from(render_scale);
    let size = |v: u32| ((f64::from(v) * factor).round() as i32).max(1);
    (size(logical.0), size(logical.1))
}

impl CosmicBg {
    /// Re-read the live wallpaper settings.
    pub fn live_reload(&mut self) {
        let config =
            config::config().map_or_else(|_| LiveConfig::default(), |c| LiveConfig::load(&c));
        if config == self.live.config {
            return;
        }
        let rebuild = config.render_scale != self.live.config.render_scale;
        self.live.config = config;
        if rebuild {
            self.live_clear();
        }
        self.live_sync();
    }

    /// Bring live surfaces in line with the displays and the settings.
    pub fn live_sync(&mut self) {
        let wanted = self.live.config.source.is_some();
        if !wanted {
            self.live_clear();
            config::report_error(None);
            return;
        }

        if self.live.gl.is_none() && !self.live.gl_failed {
            let display = self.connection.backend().display_ptr().cast();
            match gl::Gl::new(display) {
                Ok(gl) => self.live.gl = Some(gl),
                Err(err) => {
                    tracing::error!(
                        code = err.code,
                        detail = err.detail,
                        "live wallpaper unavailable"
                    );
                    config::report_error(Some(&err));
                    self.live.gl_failed = true;
                }
            }
        }
        if self.live.gl.is_none() {
            return;
        }

        if self.live.program_source != self.live.config.source {
            self.live_build_program();
        }
        if self.live.program.is_none() {
            self.live_clear_surfaces();
            return;
        }

        // Every configured layer surface cosmic-bg draws on.
        let layers: Vec<(WlOutput, WlSurface, (u32, u32), u32)> = self
            .wallpapers
            .iter()
            .flat_map(|w| w.layers.iter())
            .filter(|layer| layer.is_layer())
            .filter_map(|layer| {
                Some((
                    layer.wl_output.clone(),
                    layer.surface().clone(),
                    layer.size?,
                    layer.fractional_scale?,
                ))
            })
            .collect();

        // Drop surfaces whose parent is gone.
        let mut kept = Vec::new();
        for surface in std::mem::take(&mut self.live.surfaces) {
            if layers
                .iter()
                .any(|(_, parent, ..)| *parent == surface.parent)
            {
                kept.push(surface);
            } else {
                self.live_destroy_surface(surface);
            }
        }
        self.live.surfaces = kept;

        let render_scale = self.live.config.render_scale;
        for (output, parent, logical, scale) in layers {
            let buffer = buffer_size(logical, scale, render_scale);
            if let Some(existing) = self.live.surfaces.iter_mut().find(|s| s.parent == parent) {
                if existing.logical != logical || existing.buffer != buffer {
                    existing.egl_window.resize(buffer.0, buffer.1, 0, 0);
                    existing
                        .viewport
                        .set_destination(logical.0 as i32, logical.1 as i32);
                    existing.logical = logical;
                    existing.buffer = buffer;
                }
                continue;
            }
            match self.live_new_surface(output, parent, logical, buffer) {
                Ok(surface) => self.live.surfaces.push(surface),
                Err(err) => {
                    tracing::error!(code = err.code, detail = err.detail, "live surface failed");
                    config::report_error(Some(&err));
                }
            }
        }

        if !self.live.surfaces.is_empty() {
            self.live_start_ticking();
        }
    }

    fn live_build_program(&mut self) {
        let Some(gl) = self.live.gl.as_ref() else {
            return;
        };
        if let Some(old) = self.live.program.take() {
            old.delete(&gl.gl);
        }
        self.live.program_source = self.live.config.source.clone();
        let Some(LiveSource::Shader(path)) = &self.live.config.source else {
            return;
        };
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                let err = LiveError {
                    code: "ORB-L03".into(),
                    detail: format!("reading {}: {err}", path.display()),
                };
                tracing::error!(code = err.code, detail = err.detail, "shader unreadable");
                config::report_error(Some(&err));
                return;
            }
        };
        let _ = gl
            .egl
            .make_current(gl.display, None, None, Some(gl.context));
        match gl::Program::new(&gl.gl, &gl::fragment_source(&text)) {
            Ok(program) => {
                self.live.program = Some(program);
                self.live.started = Some(Instant::now());
                self.live.frame = 0;
                config::report_error(None);
            }
            Err(err) => {
                tracing::error!(code = err.code, detail = err.detail, path = %path.display(), "shader failed to build");
                config::report_error(Some(&err));
            }
        }
    }

    fn live_new_surface(
        &self,
        output: WlOutput,
        parent: WlSurface,
        logical: (u32, u32),
        buffer: (i32, i32),
    ) -> Result<LiveSurface, LiveError> {
        let fail = |detail: String| LiveError {
            code: "ORB-L05".into(),
            detail,
        };
        let gl = self
            .live
            .gl
            .as_ref()
            .ok_or_else(|| fail("no EGL context".into()))?;
        let subcompositor = self
            .subcompositor
            .as_ref()
            .ok_or_else(|| fail("the compositor has no wl_subcompositor".into()))?;

        let surface = self.compositor_state.create_surface(&self.qh);
        let subsurface = subcompositor.get_subsurface(&surface, &parent, &self.qh, ());
        subsurface.set_desync();
        subsurface.set_position(0, 0);
        subsurface.place_above(&parent);
        let viewport = self.viewporter.get_viewport(&surface, &self.qh, ());
        viewport.set_destination(logical.0 as i32, logical.1 as i32);
        if let Ok(region) = sctk::compositor::Region::new(&self.compositor_state) {
            region.add(0, 0, logical.0 as i32, logical.1 as i32);
            surface.set_opaque_region(Some(region.wl_region()));
        }

        let egl_window = WlEglSurface::new(surface.id(), buffer.0, buffer.1)
            .map_err(|err| fail(format!("wl_egl_window_create: {err}")))?;
        let egl_surface = unsafe {
            gl.egl.create_window_surface(
                gl.display,
                gl.config,
                egl_window.ptr() as egl::NativeWindowType,
                None,
            )
        }
        .map_err(|err| fail(format!("eglCreateWindowSurface: {err}")))?;
        // Never block in eglSwapBuffers; frame callbacks pace drawing.
        let _ = gl.egl.make_current(
            gl.display,
            Some(egl_surface),
            Some(egl_surface),
            Some(gl.context),
        );
        let _ = gl.egl.swap_interval(gl.display, 0);
        // The subsurface's position and stacking apply on the parent's next
        // commit.
        parent.commit();

        Ok(LiveSurface {
            output,
            parent,
            surface,
            subsurface,
            viewport,
            egl_window,
            egl_surface,
            logical,
            buffer,
            waiting: false,
        })
    }

    fn live_destroy_surface(&self, surface: LiveSurface) {
        if let Some(gl) = self.live.gl.as_ref() {
            let _ = gl
                .egl
                .make_current(gl.display, None, None, Some(gl.context));
            let _ = gl.egl.destroy_surface(gl.display, surface.egl_surface);
        }
        drop(surface.egl_window);
        surface.viewport.destroy();
        surface.subsurface.destroy();
        surface.surface.destroy();
        surface.parent.commit();
    }

    fn live_clear_surfaces(&mut self) {
        for surface in std::mem::take(&mut self.live.surfaces) {
            self.live_destroy_surface(surface);
        }
    }

    /// Remove every live surface and the GL program.
    fn live_clear(&mut self) {
        self.live_clear_surfaces();
        if let Some(gl) = self.live.gl.as_ref()
            && let Some(program) = self.live.program.take()
        {
            let _ = gl
                .egl
                .make_current(gl.display, None, None, Some(gl.context));
            program.delete(&gl.gl);
        }
        self.live.program_source = None;
    }

    fn live_start_ticking(&mut self) {
        if self.live.ticking {
            return;
        }
        self.live.ticking = true;
        let result = self
            .loop_handle
            .insert_source(Timer::immediate(), |_, (), state| {
                if state.live.surfaces.is_empty() {
                    state.live.ticking = false;
                    return TimeoutAction::Drop;
                }
                state.live_tick();
                TimeoutAction::ToDuration(Duration::from_secs_f64(
                    1.0 / f64::from(state.live.config.fps),
                ))
            });
        if let Err(err) = result {
            tracing::error!(?err, "couldn't start the live wallpaper timer");
            self.live.ticking = false;
        }
    }

    fn live_paused_everywhere(&mut self) -> bool {
        self.live.config.pause_on_battery && self.live.power.on_battery()
    }

    fn live_tick(&mut self) {
        if self.live_paused_everywhere() {
            return;
        }
        let Some(gl) = self.live.gl.as_ref() else {
            return;
        };
        let Some(program) = self.live.program.as_ref() else {
            return;
        };
        let now = Instant::now();
        let started = *self.live.started.get_or_insert(now);
        let time_delta = self
            .live
            .last_frame
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        let seconds_of_day = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| (d.as_secs_f64() % 86_400.0) as f32);

        let mut drew = false;
        for surface in &mut self.live.surfaces {
            if surface.waiting {
                continue;
            }
            if self.live.config.pause_when_fullscreen
                && self.live.fullscreen_outputs.contains(&surface.output)
            {
                continue;
            }
            if gl
                .egl
                .make_current(
                    gl.display,
                    Some(surface.egl_surface),
                    Some(surface.egl_surface),
                    Some(gl.context),
                )
                .is_err()
            {
                continue;
            }
            program.draw(
                &gl.gl,
                &gl::Uniforms {
                    width: surface.buffer.0 as f32,
                    height: surface.buffer.1 as f32,
                    time: now.duration_since(started).as_secs_f32(),
                    time_delta,
                    frame_rate: self.live.config.fps as f32,
                    frame: self.live.frame,
                    date: [0.0, 0.0, 0.0, seconds_of_day],
                },
            );
            surface.surface.frame(&self.qh, surface.surface.clone());
            surface.waiting = true;
            if let Err(err) = gl.egl.swap_buffers(gl.display, surface.egl_surface) {
                tracing::warn!(?err, "eglSwapBuffers failed");
                surface.waiting = false;
            }
            drew = true;
        }
        if drew {
            self.live.frame = self.live.frame.wrapping_add(1);
            self.live.last_frame = Some(now);
        }
    }

    /// A frame callback arrived. `true` if it was for a live surface.
    pub fn live_frame(&mut self, surface: &WlSurface) -> bool {
        if let Some(live) = self
            .live
            .surfaces
            .iter_mut()
            .find(|s| s.surface == *surface)
        {
            live.waiting = false;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::buffer_size;

    #[test]
    fn buffers_follow_scale_and_render_scale() {
        assert_eq!(buffer_size((1280, 800), 240, 0.5), (1280, 800));
        assert_eq!(buffer_size((1280, 800), 240, 1.0), (2560, 1600));
        assert_eq!(buffer_size((1707, 1067), 180, 0.25), (640, 400));
        assert_eq!(buffer_size((1, 1), 120, 0.25), (1, 1));
    }
}
