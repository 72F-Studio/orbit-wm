// SPDX-License-Identifier: MPL-2.0

//! Orbit: one EGL context for every display, and the shader program that
//! draws live wallpapers in it.

use super::config::LiveError;
use glow::HasContext;
use khronos_egl as egl;
use std::ffi::c_void;

pub type Egl = egl::DynamicInstance<egl::EGL1_4>;

pub struct Gl {
    pub egl: Egl,
    pub display: egl::Display,
    pub config: egl::Config,
    pub context: egl::Context,
    pub gl: glow::Context,
}

impl std::fmt::Debug for Gl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gl").finish_non_exhaustive()
    }
}

fn error(code: &str, detail: impl Into<String>) -> LiveError {
    LiveError {
        code: code.to_owned(),
        detail: detail.into(),
    }
}

impl Gl {
    /// Set up OpenGL ES 3 on the Wayland connection's display.
    ///
    /// # Errors
    ///
    /// `ORB-L01` when libEGL can't be loaded, `ORB-L02` when it can't give an
    /// OpenGL ES 3 context.
    pub fn new(wayland_display: *mut c_void) -> Result<Self, LiveError> {
        let lib = unsafe { libloading::Library::new("libEGL.so.1") }
            .map_err(|err| error("ORB-L01", format!("loading libEGL.so.1: {err}")))?;
        let egl = unsafe { Egl::load_required_from(lib) }
            .map_err(|err| error("ORB-L01", format!("loading EGL 1.4 symbols: {err}")))?;

        let display = unsafe { egl.get_display(wayland_display) }
            .ok_or_else(|| error("ORB-L02", "eglGetDisplay returned no display"))?;
        egl.initialize(display)
            .map_err(|err| error("ORB-L02", format!("eglInitialize: {err}")))?;
        egl.bind_api(egl::OPENGL_ES_API)
            .map_err(|err| error("ORB-L02", format!("eglBindAPI: {err}")))?;

        let attributes = [
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::NONE,
        ];
        let config = egl
            .choose_first_config(display, &attributes)
            .map_err(|err| error("ORB-L02", format!("eglChooseConfig: {err}")))?
            .ok_or_else(|| error("ORB-L02", "no EGL config for OpenGL ES 3"))?;

        let context_attributes = [egl::CONTEXT_MAJOR_VERSION, 3, egl::NONE];
        let context = egl
            .create_context(display, config, None, &context_attributes)
            .map_err(|err| error("ORB-L02", format!("eglCreateContext: {err}")))?;
        egl.make_current(display, None, None, Some(context))
            .map_err(|err| error("ORB-L02", format!("eglMakeCurrent (surfaceless): {err}")))?;

        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                egl.get_proc_address(name)
                    .map_or(std::ptr::null(), |f| f as *const c_void)
            })
        };

        Ok(Self {
            egl,
            display,
            config,
            context,
            gl,
        })
    }
}

impl Gl {
    /// Make the context current without a display's surface.
    pub fn make_surfaceless(&self) {
        let _ = self
            .egl
            .make_current(self.display, None, None, Some(self.context));
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        let _ = self.egl.make_current(self.display, None, None, None);
        let _ = self.egl.destroy_context(self.display, self.context);
        let _ = self.egl.terminate(self.display);
    }
}

const VERTEX: &str = "#version 300 es
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}
";

/// Shadertoy's inputs, so most of its shaders paste in unchanged. The
/// channels are empty textures for now.
const SHADERTOY_PRELUDE: &str = "#version 300 es
precision highp float;
precision highp int;
uniform vec3 iResolution;
uniform float iTime;
uniform float iTimeDelta;
uniform float iFrameRate;
uniform int iFrame;
uniform vec4 iMouse;
uniform vec4 iDate;
uniform float iChannelTime[4];
uniform vec3 iChannelResolution[4];
uniform sampler2D iChannel0;
uniform sampler2D iChannel1;
uniform sampler2D iChannel2;
uniform sampler2D iChannel3;
out vec4 orbitFragColor;
";

const SHADERTOY_MAIN: &str = "
void main() {
    vec4 color = vec4(0.0, 0.0, 0.0, 1.0);
    mainImage(color, gl_FragCoord.xy);
    orbitFragColor = vec4(color.rgb, 1.0);
}
";

/// Build the fragment shader source from a file's text.
#[must_use]
pub fn fragment_source(text: &str) -> String {
    if text.contains("mainImage") {
        // A `#version` line in a pasted shader would come after ours.
        let body = text
            .lines()
            .filter(|line| !line.trim_start().starts_with("#version"))
            .collect::<Vec<_>>()
            .join("\n");
        format!("{SHADERTOY_PRELUDE}#line 1\n{body}\n{SHADERTOY_MAIN}")
    } else {
        text.to_owned()
    }
}

#[derive(Debug)]
pub struct Program {
    program: glow::Program,
    vertex_array: glow::VertexArray,
    resolution: Option<glow::UniformLocation>,
    time: Option<glow::UniformLocation>,
    time_delta: Option<glow::UniformLocation>,
    frame_rate: Option<glow::UniformLocation>,
    frame: Option<glow::UniformLocation>,
    date: Option<glow::UniformLocation>,
}

pub struct Uniforms {
    pub width: f32,
    pub height: f32,
    pub time: f32,
    pub time_delta: f32,
    pub frame_rate: f32,
    pub frame: i32,
    pub date: [f32; 4],
}

impl Program {
    /// Compile and link a fragment shader.
    ///
    /// # Errors
    ///
    /// `ORB-L04` with the compiler's log when the shader doesn't build.
    pub fn new(gl: &glow::Context, fragment: &str) -> Result<Self, LiveError> {
        unsafe {
            let program = gl
                .create_program()
                .map_err(|err| error("ORB-L04", format!("glCreateProgram: {err}")))?;
            let mut shaders = Vec::new();
            for (kind, source) in [
                (glow::VERTEX_SHADER, VERTEX),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl
                    .create_shader(kind)
                    .map_err(|err| error("ORB-L04", format!("glCreateShader: {err}")))?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    let log = gl.get_shader_info_log(shader);
                    gl.delete_shader(shader);
                    gl.delete_program(program);
                    return Err(error("ORB-L04", log.trim().to_owned()));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.link_program(program);
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            if !gl.get_program_link_status(program) {
                let log = gl.get_program_info_log(program);
                gl.delete_program(program);
                return Err(error("ORB-L04", log.trim().to_owned()));
            }
            let vertex_array = gl
                .create_vertex_array()
                .map_err(|err| error("ORB-L04", format!("glCreateVertexArray: {err}")))?;
            let at = |name| gl.get_uniform_location(program, name);
            Ok(Self {
                resolution: at("iResolution"),
                time: at("iTime"),
                time_delta: at("iTimeDelta"),
                frame_rate: at("iFrameRate"),
                frame: at("iFrame"),
                date: at("iDate"),
                program,
                vertex_array,
            })
        }
    }

    pub fn draw(&self, gl: &glow::Context, u: &Uniforms) {
        unsafe {
            gl.viewport(0, 0, u.width as i32, u.height as i32);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.uniform_3_f32(self.resolution.as_ref(), u.width, u.height, 1.0);
            gl.uniform_1_f32(self.time.as_ref(), u.time);
            gl.uniform_1_f32(self.time_delta.as_ref(), u.time_delta);
            gl.uniform_1_f32(self.frame_rate.as_ref(), u.frame_rate);
            gl.uniform_1_i32(self.frame.as_ref(), u.frame);
            gl.uniform_4_f32(
                self.date.as_ref(),
                u.date[0],
                u.date[1],
                u.date[2],
                u.date[3],
            );
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    pub fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_vertex_array(self.vertex_array);
            gl.delete_program(self.program);
        }
    }
}

/// The texture a video frame is drawn into, and the program that puts it on a
/// display.
#[derive(Debug)]
pub struct VideoTarget {
    framebuffer: glow::Framebuffer,
    texture: glow::Texture,
    pub size: (i32, i32),
}

impl VideoTarget {
    pub fn new(gl: &glow::Context, size: (i32, i32)) -> Option<Self> {
        unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::RGBA8, size.0, size.1);
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            let Ok(framebuffer) = gl.create_framebuffer() else {
                gl.delete_texture(texture);
                return None;
            };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            Some(Self {
                framebuffer,
                texture,
                size,
            })
        }
    }

    pub fn framebuffer_id(&self) -> i32 {
        self.framebuffer.0.get() as i32
    }

    pub fn delete(self, gl: &glow::Context) {
        unsafe {
            gl.delete_framebuffer(self.framebuffer);
            gl.delete_texture(self.texture);
        }
    }
}

/// Draws the video texture so it fills a display, cropping what doesn't fit.
pub const VIDEO_FRAGMENT: &str = "#version 300 es
precision highp float;
uniform sampler2D iChannel0;
uniform vec3 iResolution;
out vec4 color;
void main() {
    vec2 video = vec2(textureSize(iChannel0, 0));
    vec2 uv = gl_FragCoord.xy / iResolution.xy;
    vec2 fit = iResolution.xy / video;
    uv = (uv - 0.5) * fit / max(fit.x, fit.y) + 0.5;
    color = vec4(texture(iChannel0, uv).rgb, 1.0);
}
";

impl Program {
    /// Draw a video frame with a program built from [`VIDEO_FRAGMENT`].
    pub fn draw_video(&self, gl: &glow::Context, target: &VideoTarget, size: (i32, i32)) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.viewport(0, 0, size.0, size.1);
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(target.texture));
            gl.uniform_3_f32(self.resolution.as_ref(), size.0 as f32, size.1 as f32, 1.0);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadertoy_code_gets_the_prelude_and_a_main() {
        let source = fragment_source(
            "#version 300 es\nvoid mainImage(out vec4 c, in vec2 p) { c = vec4(1.0); }",
        );
        assert!(source.starts_with("#version 300 es\n"));
        assert_eq!(source.matches("#version").count(), 1);
        assert!(source.contains("uniform float iTime;"));
        assert!(source.contains("mainImage(color, gl_FragCoord.xy);"));
    }

    #[test]
    fn full_shaders_are_left_alone() {
        let text = "#version 300 es\nprecision mediump float;\nout vec4 c;\nvoid main() { c = vec4(1.0); }";
        assert_eq!(fragment_source(text), text);
    }
}
