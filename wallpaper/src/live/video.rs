// SPDX-License-Identifier: MPL-2.0

//! Orbit: video wallpapers, played by libmpv into an OpenGL texture.
//!
//! libmpv is loaded when a video is first played, so it stays an optional
//! dependency. One player feeds every display: it draws each frame into a
//! texture, which is then cropped to fill each display.

use super::config::LiveError;
use super::gl::{Gl, VideoTarget};
use sctk::reexports::calloop::ping::Ping;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

// The parts of libmpv's client API 2.x used here, from mpv/client.h,
// mpv/render.h and mpv/render_gl.h.
const FORMAT_FLAG: c_int = 3;
const EVENT_NONE: c_int = 0;
const EVENT_END_FILE: c_int = 7;
const END_FILE_REASON_ERROR: c_int = 4;
const PARAM_INVALID: c_int = 0;
const PARAM_API_TYPE: c_int = 1;
const PARAM_OPENGL_INIT_PARAMS: c_int = 2;
const PARAM_OPENGL_FBO: c_int = 3;
const PARAM_FLIP_Y: c_int = 4;
const PARAM_WL_DISPLAY: c_int = 9;
const PARAM_BLOCK_FOR_TARGET_TIME: c_int = 12;
const UPDATE_FRAME: u64 = 1;

#[repr(C)]
struct Event {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct EndFile {
    reason: c_int,
    error: c_int,
}

#[repr(C)]
struct RenderParam {
    kind: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct OpenGlInitParams {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
struct OpenGlFbo {
    fbo: c_int,
    w: c_int,
    h: c_int,
    internal_format: c_int,
}

type Handle = *mut c_void;
type RenderContext = *mut c_void;
type UpdateCallback = Option<unsafe extern "C" fn(*mut c_void)>;

macro_rules! mpv_api {
    ($($field:ident: $symbol:literal fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Api {
            $($field: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Keeps the functions above valid.
            _library: libloading::Library,
        }

        impl Api {
            fn load() -> Result<Self, libloading::Error> {
                // SAFETY: the signatures match libmpv's headers for the
                // `.so.2` ABI.
                unsafe {
                    let library = libloading::Library::new("libmpv.so.2")?;
                    Ok(Self {
                        $($field: *library.get($symbol)?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

mpv_api! {
    create: b"mpv_create\0" fn() -> Handle;
    initialize: b"mpv_initialize\0" fn(Handle) -> c_int;
    terminate_destroy: b"mpv_terminate_destroy\0" fn(Handle);
    set_option_string: b"mpv_set_option_string\0" fn(Handle, *const c_char, *const c_char) -> c_int;
    set_property: b"mpv_set_property\0" fn(Handle, *const c_char, c_int, *mut c_void) -> c_int;
    command: b"mpv_command\0" fn(Handle, *mut *const c_char) -> c_int;
    wait_event: b"mpv_wait_event\0" fn(Handle, f64) -> *mut Event;
    error_string: b"mpv_error_string\0" fn(c_int) -> *const c_char;
    render_create: b"mpv_render_context_create\0" fn(*mut RenderContext, Handle, *mut RenderParam) -> c_int;
    render_set_callback: b"mpv_render_context_set_update_callback\0" fn(RenderContext, UpdateCallback, *mut c_void);
    render_update: b"mpv_render_context_update\0" fn(RenderContext) -> u64;
    render: b"mpv_render_context_render\0" fn(RenderContext, *mut RenderParam) -> c_int;
    render_free: b"mpv_render_context_free\0" fn(RenderContext);
}

/// Player options. Nothing from the user's own mpv setup is read, and no
/// audio is opened.
const OPTIONS: [(&CStr, &CStr); 13] = [
    (c"config", c"no"),
    (c"terminal", c"no"),
    (c"load-scripts", c"no"),
    (c"ytdl", c"no"),
    (c"osc", c"no"),
    (c"input-default-bindings", c"no"),
    (c"stop-screensaver", c"no"),
    (c"audio", c"no"),
    (c"sid", c"no"),
    (c"vo", c"libmpv"),
    (c"hwdec", c"auto-safe"),
    (c"loop-file", c"inf"),
    // Fill the texture instead of adding black bars.
    (c"panscan", c"1.0"),
];

pub struct Video {
    api: Api,
    handle: Handle,
    render: RenderContext,
    /// What the update callback points at; freed after the render context.
    _ping: Box<Ping>,
    paused: bool,
    target: Option<VideoTarget>,
}

impl std::fmt::Debug for Video {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Video")
            .field("paused", &self.paused)
            .finish_non_exhaustive()
    }
}

/// Called by mpv on its own thread when a new frame may be ready.
unsafe extern "C" fn on_update(ping: *mut c_void) {
    // SAFETY: `ping` is the boxed `Ping` in `Video`, which outlives the
    // render context that calls this.
    unsafe { &*ping.cast::<Ping>() }.ping();
}

unsafe extern "C" fn get_proc_address(gl: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `gl` is the `Gl` passed to `Video::new`, which is boxed and
    // outlives the video, and mpv passes a valid C string.
    let (gl, name) = unsafe { (&*gl.cast::<Gl>(), CStr::from_ptr(name)) };
    name.to_str()
        .ok()
        .and_then(|name| gl.egl.get_proc_address(name))
        .map_or(std::ptr::null_mut(), |f| f as *mut c_void)
}

impl Video {
    /// Start playing a file. `gl`'s context must be current, and `gl` must
    /// stay at its address until the video is dropped.
    ///
    /// # Errors
    ///
    /// `ORB-L06` when libmpv can't be loaded, `ORB-L07` when it can't start.
    /// Problems with the file itself come later, from [`Video::problem`].
    pub fn new(
        gl: &Gl,
        wayland_display: *mut c_void,
        path: &Path,
        ping: Ping,
    ) -> Result<Self, LiveError> {
        let api = Api::load().map_err(|err| LiveError {
            code: "ORB-L06".into(),
            detail: format!("loading libmpv.so.2: {err}"),
        })?;
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|err| LiveError {
            code: "ORB-L07".into(),
            detail: format!("video path: {err}"),
        })?;

        // SAFETY: calls follow libmpv's documented order. `Video` owns the
        // handles from here on, so an early return drops them.
        unsafe {
            let handle = (api.create)();
            if handle.is_null() {
                return Err(LiveError {
                    code: "ORB-L07".into(),
                    detail: "mpv_create returned nothing".into(),
                });
            }
            let mut video = Self {
                api,
                handle,
                render: std::ptr::null_mut(),
                _ping: Box::new(ping),
                paused: false,
                target: None,
            };
            for (name, value) in OPTIONS {
                // Builds of mpv without a feature lack its option.
                let _ = (video.api.set_option_string)(handle, name.as_ptr(), value.as_ptr());
            }
            video.check("mpv_initialize", (video.api.initialize)(handle))?;

            let mut init = OpenGlInitParams {
                get_proc_address,
                get_proc_address_ctx: std::ptr::from_ref(gl).cast_mut().cast(),
            };
            let mut params = [
                param(PARAM_API_TYPE, c"opengl".as_ptr().cast_mut().cast()),
                param(PARAM_OPENGL_INIT_PARAMS, (&raw mut init).cast()),
                // Lets hardware decoders share frames with OpenGL.
                param(PARAM_WL_DISPLAY, wayland_display),
                param(PARAM_INVALID, std::ptr::null_mut()),
            ];
            let mut render = std::ptr::null_mut();
            let created = (video.api.render_create)(&raw mut render, handle, params.as_mut_ptr());
            video.check("mpv_render_context_create", created)?;
            video.render = render;
            (video.api.render_set_callback)(
                render,
                Some(on_update),
                std::ptr::from_ref::<Ping>(&video._ping).cast_mut().cast(),
            );

            let mut command = [c"loadfile".as_ptr(), path.as_ptr(), std::ptr::null()];
            let loaded = (video.api.command)(handle, command.as_mut_ptr());
            video.check("loadfile", loaded)?;
            Ok(video)
        }
    }

    fn check(&self, what: &str, code: c_int) -> Result<(), LiveError> {
        if code >= 0 {
            return Ok(());
        }
        Err(LiveError {
            code: "ORB-L07".into(),
            detail: format!("{what}: {}", self.describe(code)),
        })
    }

    fn describe(&self, code: c_int) -> String {
        // SAFETY: mpv returns a static string for every code.
        unsafe { CStr::from_ptr((self.api.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn set_paused(&mut self, paused: bool) {
        if paused == self.paused {
            return;
        }
        let mut flag = c_int::from(paused);
        // SAFETY: the pause property is a flag, passed as an int.
        let result = unsafe {
            (self.api.set_property)(
                self.handle,
                c"pause".as_ptr(),
                FORMAT_FLAG,
                (&raw mut flag).cast(),
            )
        };
        if result >= 0 {
            self.paused = paused;
        }
    }

    /// Handle mpv's events. `ORB-L08` when the file can't be played.
    pub fn problem(&mut self) -> Option<LiveError> {
        loop {
            // SAFETY: the event is valid until the next `wait_event`.
            let (id, data) = unsafe {
                let event = &*(self.api.wait_event)(self.handle, 0.0);
                (event.event_id, event.data)
            };
            match id {
                EVENT_NONE => return None,
                EVENT_END_FILE if !data.is_null() => {
                    // SAFETY: this event carries an `mpv_event_end_file`.
                    let end = unsafe { &*data.cast::<EndFile>() };
                    if end.reason == END_FILE_REASON_ERROR {
                        return Some(LiveError {
                            code: "ORB-L08".into(),
                            detail: self.describe(end.error),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// Draw the next frame into the texture, when there is one. The context
    /// must be current.
    pub fn render(&mut self, gl: &Gl, size: (i32, i32)) -> bool {
        // SAFETY: `render` is a live context, and the parameters outlive the
        // calls that read them.
        unsafe {
            if (self.api.render_update)(self.render) & UPDATE_FRAME == 0 {
                return false;
            }
            if self.target.as_ref().is_none_or(|t| t.size != size) {
                if let Some(old) = self.target.take() {
                    old.delete(&gl.gl);
                }
                self.target = VideoTarget::new(&gl.gl, size);
            }
            let Some(target) = &self.target else {
                return false;
            };
            let mut fbo = OpenGlFbo {
                fbo: target.framebuffer_id(),
                w: size.0,
                h: size.1,
                internal_format: 0,
            };
            // OpenGL's origin is bottom left.
            let mut flip: c_int = 1;
            // Never sleep in here; this is the Wayland event loop's thread.
            let mut block: c_int = 0;
            let mut params = [
                param(PARAM_OPENGL_FBO, (&raw mut fbo).cast()),
                param(PARAM_FLIP_Y, (&raw mut flip).cast()),
                param(PARAM_BLOCK_FOR_TARGET_TIME, (&raw mut block).cast()),
                param(PARAM_INVALID, std::ptr::null_mut()),
            ];
            (self.api.render)(self.render, params.as_mut_ptr()) >= 0
        }
    }

    pub fn target(&self) -> Option<&VideoTarget> {
        self.target.as_ref()
    }

    /// Free the player and its texture. The context must be current.
    pub fn delete(mut self, gl: &Gl) {
        if let Some(target) = self.target.take() {
            target.delete(&gl.gl);
        }
    }
}

fn param(kind: c_int, data: *mut c_void) -> RenderParam {
    RenderParam { kind, data }
}

impl Drop for Video {
    fn drop(&mut self) {
        // SAFETY: the render context goes before its player, as libmpv asks.
        unsafe {
            if !self.render.is_null() {
                (self.api.render_set_callback)(self.render, None, std::ptr::null_mut());
                (self.api.render_free)(self.render);
            }
            (self.api.terminate_destroy)(self.handle);
        }
    }
}
