// SPDX-License-Identifier: MPL-2.0

//! Orbit: settings for live wallpapers, kept apart from COSMIC's own
//! background config so COSMIC Settings keeps working unchanged.

use cosmic_config::{Config, ConfigGet, ConfigSet};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const NAME: &str = "com.studio72f.OrbitWallpaper";
pub const VERSION: u64 = 1;

pub const SOURCE: &str = "source";
pub const FPS: &str = "fps";
pub const RENDER_SCALE: &str = "render-scale";
pub const PAUSE_ON_BATTERY: &str = "pause-on-battery";
pub const PAUSE_WHEN_FULLSCREEN: &str = "pause-when-fullscreen";

/// State key the service writes when a live wallpaper can't play.
pub const LAST_ERROR: &str = "last-error";

/// What plays on top of the static wallpaper.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub enum LiveSource {
    /// A fragment shader. Shadertoy's `mainImage` form or a full shader.
    Shader(PathBuf),
    /// A video file, looped without sound.
    Video(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveConfig {
    /// `None` shows COSMIC's static wallpaper only.
    pub source: Option<LiveSource>,
    /// Frames per second for shaders, 1 to 144. Videos keep their own rate.
    pub fps: u32,
    /// Fraction of the display's pixels a shader renders, 0.25 to 1. Videos
    /// use all of them.
    pub render_scale: f32,
    pub pause_on_battery: bool,
    pub pause_when_fullscreen: bool,
}

impl Default for LiveConfig {
    fn default() -> Self {
        Self {
            source: None,
            fps: 30,
            render_scale: 0.5,
            pause_on_battery: true,
            pause_when_fullscreen: true,
        }
    }
}

impl LiveConfig {
    #[must_use]
    pub fn load(config: &Config) -> Self {
        let defaults = Self::default();
        Self {
            source: config.get::<Option<LiveSource>>(SOURCE).ok().flatten(),
            fps: config.get::<u32>(FPS).unwrap_or(defaults.fps).clamp(1, 144),
            render_scale: config
                .get::<f32>(RENDER_SCALE)
                .unwrap_or(defaults.render_scale)
                .clamp(0.25, 1.0),
            pause_on_battery: config
                .get::<bool>(PAUSE_ON_BATTERY)
                .unwrap_or(defaults.pause_on_battery),
            pause_when_fullscreen: config
                .get::<bool>(PAUSE_WHEN_FULLSCREEN)
                .unwrap_or(defaults.pause_when_fullscreen),
        }
    }
}

/// The settings config.
///
/// # Errors
///
/// Fails if cosmic-config paths are missing or cannot be created.
pub fn config() -> Result<Config, cosmic_config::Error> {
    Config::new(NAME, VERSION)
}

/// The state the service reports back in, such as the last error.
///
/// # Errors
///
/// Fails if cosmic-config paths are missing or cannot be created.
pub fn state() -> Result<Config, cosmic_config::Error> {
    Config::new_state(NAME, VERSION)
}

/// A live wallpaper problem, with a stable code for reports.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct LiveError {
    pub code: String,
    pub detail: String,
}

pub fn report_error(error: Option<&LiveError>) {
    let Ok(state) = state() else {
        return;
    };
    let current = state.get::<Option<LiveError>>(LAST_ERROR).ok().flatten();
    if current.as_ref() != error {
        let _ = state.set(LAST_ERROR, error.cloned());
    }
}
