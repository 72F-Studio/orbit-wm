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
pub mod video;

use crate::CosmicBg;
use config::{LiveConfig, LiveError, LiveSource};
use khronos_egl as egl;
use sctk::reexports::calloop::RegistrationToken;
use sctk::reexports::calloop::ping::make_ping;
use sctk::reexports::calloop::timer::{TimeoutAction, Timer};
use sctk::reexports::client::protocol::wl_output::WlOutput;
use sctk::reexports::client::protocol::wl_subsurface::WlSubsurface;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Proxy, QueueHandle};
use sctk::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use wayland_egl::WlEglSurface;

#[derive(Debug, Default)]
pub struct Live {
    pub config: LiveConfig,
    /// The playing video. Before `gl`, so it's dropped first.
    video: Option<video::Video>,
    /// The event source that mpv wakes when a frame is ready.
    video_wakeup: Option<RegistrationToken>,
    /// Boxed, because libmpv keeps a pointer to it.
    gl: Option<Box<gl::Gl>>,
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
    /// When the outstanding frame was sent.
    sent: Instant,
    /// A video frame is ready that this display hasn't shown.
    stale: bool,
}

/// How often to check whether a video should pause.
const VIDEO_CHECK: Duration = Duration::from_millis(500);
/// A display that hasn't shown a frame for this long is hidden.
const HIDDEN_AFTER: Duration = Duration::from_secs(1);

impl std::fmt::Debug for LiveSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveSurface")
            .field("output", &self.output.id())
            .field("logical", &self.logical)
            .field("buffer", &self.buffer)
            .finish_non_exhaustive()
    }
}

impl LiveSurface {
    /// Send what was drawn, and ask to be told when it's shown.
    fn present(&mut self, gl: &gl::Gl, qh: &QueueHandle<CosmicBg>) {
        self.surface.frame(qh, self.surface.clone());
        self.waiting = true;
        self.sent = Instant::now();
        if let Err(err) = gl.egl.swap_buffers(gl.display, self.egl_surface) {
            tracing::warn!(?err, "eglSwapBuffers failed");
            self.waiting = false;
        }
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
                Ok(gl) => self.live.gl = Some(Box::new(gl)),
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
            self.live_load();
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

        // Scaling down saves shader work. A video is decoded at its own size
        // either way, so it gets every pixel.
        let render_scale = match self.live.config.source {
            Some(LiveSource::Video(_)) => 1.0,
            _ => self.live.config.render_scale,
        };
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
                    existing.stale = true;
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

    /// Load what the settings ask for, replacing what played before.
    fn live_load(&mut self) {
        self.live_unload();
        self.live.program_source = self.live.config.source.clone();
        let loaded = match self.live.config.source.clone() {
            Some(LiveSource::Shader(path)) => self.live_load_shader(&path),
            Some(LiveSource::Video(path)) => self.live_load_video(&path),
            None => Ok(()),
        };
        if let Err(err) = &loaded {
            tracing::error!(
                code = err.code,
                detail = err.detail,
                "live wallpaper can't play"
            );
            self.live_unload();
            // Remember it, so it isn't retried on every display change.
            self.live.program_source = self.live.config.source.clone();
        }
        config::report_error(loaded.err().as_ref());
    }

    fn live_load_shader(&mut self, path: &Path) -> Result<(), LiveError> {
        let Some(gl) = self.live.gl.as_ref() else {
            return Ok(());
        };
        let text = std::fs::read_to_string(path).map_err(|err| LiveError {
            code: "ORB-L03".into(),
            detail: format!("reading {}: {err}", path.display()),
        })?;
        gl.make_surfaceless();
        self.live.program = Some(gl::Program::new(&gl.gl, &gl::fragment_source(&text))?);
        self.live.started = Some(Instant::now());
        self.live.frame = 0;
        Ok(())
    }

    fn live_load_video(&mut self, path: &Path) -> Result<(), LiveError> {
        let Some(gl) = self.live.gl.as_ref() else {
            return Ok(());
        };
        gl.make_surfaceless();
        self.live.program = Some(gl::Program::new(&gl.gl, gl::VIDEO_FRAGMENT)?);
        let failed = |detail: String| LiveError {
            code: "ORB-L07".into(),
            detail,
        };
        let (ping, source) = make_ping().map_err(|err| failed(format!("eventfd: {err}")))?;
        let token = self
            .loop_handle
            .insert_source(source, |(), (), state| state.live_video_frame())
            .map_err(|err| failed(format!("event loop: {err}")))?;
        self.live.video_wakeup = Some(token);
        let display = self.connection.backend().display_ptr().cast();
        self.live.video = Some(video::Video::new(gl, display, path, ping)?);
        Ok(())
    }

    /// Free the shader or video, keeping the surfaces.
    fn live_unload(&mut self) {
        if let Some(gl) = self.live.gl.as_ref() {
            gl.make_surfaceless();
            if let Some(video) = self.live.video.take() {
                video.delete(gl);
            }
            if let Some(program) = self.live.program.take() {
                program.delete(&gl.gl);
            }
        }
        if let Some(token) = self.live.video_wakeup.take() {
            self.loop_handle.remove(token);
        }
        self.live.program_source = None;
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
            sent: Instant::now(),
            stale: true,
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

    /// Remove every live surface and what played on them.
    fn live_clear(&mut self) {
        self.live_clear_surfaces();
        self.live_unload();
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
                if state.live.video.is_some() {
                    state.live_video_check();
                    return TimeoutAction::ToDuration(VIDEO_CHECK);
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
            surface.present(gl, &self.qh);
            drew = true;
        }
        if drew {
            self.live.frame = self.live.frame.wrapping_add(1);
            self.live.last_frame = Some(now);
        }
    }

    /// Stop a video that failed, and pause one nobody can see.
    fn live_video_check(&mut self) {
        if let Some(err) = self.live.video.as_mut().and_then(video::Video::problem) {
            tracing::error!(
                code = err.code,
                detail = err.detail,
                "video wallpaper stopped"
            );
            config::report_error(Some(&err));
            let source = self.live.program_source.clone();
            self.live_clear();
            // Remember it, so the same file isn't retried until it changes.
            self.live.program_source = source;
            return;
        }
        let hidden = self.live.surfaces.iter().all(|s| {
            (s.waiting && s.sent.elapsed() > HIDDEN_AFTER)
                || (self.live.config.pause_when_fullscreen
                    && self.live.fullscreen_outputs.contains(&s.output))
        });
        let paused = hidden || self.live_paused_everywhere();
        if let Some(video) = self.live.video.as_mut() {
            video.set_paused(paused);
        }
    }

    /// mpv may have a new frame.
    fn live_video_frame(&mut self) {
        let (Some(gl), Some(video)) = (self.live.gl.as_ref(), self.live.video.as_mut()) else {
            return;
        };
        // One texture, as large as the largest display needs.
        let Some(size) = self
            .live
            .surfaces
            .iter()
            .map(|s| s.buffer)
            .max_by_key(|(w, h)| i64::from(*w) * i64::from(*h))
        else {
            return;
        };
        gl.make_surfaceless();
        if video.render(gl, size) {
            for surface in &mut self.live.surfaces {
                surface.stale = true;
            }
            self.live_video_present();
        }
    }

    /// Show the current video frame on displays that are ready for it.
    fn live_video_present(&mut self) {
        let (Some(gl), Some(program), Some(target)) = (
            self.live.gl.as_ref(),
            self.live.program.as_ref(),
            self.live.video.as_ref().and_then(video::Video::target),
        ) else {
            return;
        };
        for surface in &mut self.live.surfaces {
            if surface.waiting || !surface.stale {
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
            program.draw_video(&gl.gl, target, surface.buffer);
            surface.present(gl, &self.qh);
            surface.stale = false;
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
            // A video frame may have come while this display was busy.
            self.live_video_present();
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
