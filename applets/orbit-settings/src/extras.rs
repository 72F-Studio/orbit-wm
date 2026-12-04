// SPDX-License-Identifier: GPL-3.0-only

//! What the window changes outside the compositor's own settings and corners,
//! as paths for the command line: panel opacity, desktop icons, Bluetooth
//! audio and live wallpapers. Each goes through the same code as the window.
//! None of these are part of export and import, in the window or here.

use crate::{
    bluetooth, desktop,
    failure::Failure,
    wallpaper::{self, Wallpaper, config as live},
};
use cosmic::cosmic_config::{Config, CosmicConfigEntry};
use orbit_applet_glass::{
    config::{APPLET_CONFIG_ID as GLASS_ID, GlassPrefs},
    theme_alpha,
};

pub const PATHS: [&str; 10] = [
    "panel_opacity",
    "desktop.icons",
    "desktop.trash",
    "desktop.drives",
    "bluetooth.audio_sink",
    "wallpaper.source",
    "wallpaper.fps",
    "wallpaper.render_scale",
    "wallpaper.pause_on_battery",
    "wallpaper.pause_when_fullscreen",
];

fn bad(path: &str, wants: &str) -> Failure {
    Failure::new("ORB-P21", format!("{path}: expected {wants}"))
}

fn on_off(path: &str, text: &str) -> Result<bool, Failure> {
    match text {
        "true" | "on" => Ok(true),
        "false" | "off" => Ok(false),
        _ => Err(bad(path, "true or false")),
    }
}

fn number(path: &str, text: &str, (min, max): (f64, f64)) -> Result<f64, Failure> {
    text.parse::<f64>()
        .ok()
        .filter(|v| (min..=max).contains(v))
        .ok_or_else(|| bad(path, &format!("{min} to {max}")))
}

fn glass_prefs() -> Result<(Config, GlassPrefs), Failure> {
    let file = Config::new(GLASS_ID, GlassPrefs::VERSION)
        .map_err(|e| Failure::new("ORB-P24", format!("{GLASS_ID}: {e}")))?;
    let mut prefs = GlassPrefs::default();
    prefs.refresh(&file);
    Ok((file, prefs))
}

fn glass_failure(e: theme_alpha::AlphaError) -> Failure {
    Failure::new("ORB-P24", format!("{}: {}", e.code, e.detail))
}

/// Glass was switched on or off: panel opacity goes with it.
pub fn glass_switched(enabled: bool) -> Result<(), Failure> {
    let (file, mut prefs) = glass_prefs()?;
    if prefs.opacity.is_none() {
        return Ok(());
    }
    theme_alpha::sync(&mut prefs, Some(&file), enabled).map_err(glass_failure)
}

fn open_desktop() -> Result<(Config, desktop::FilesDesktop), Failure> {
    desktop::open().map_err(|e| Failure::new("ORB-P18", format!("{}: {e}", desktop::FILES_ID)))
}

/// The value at `path`, the way `set` takes it.
pub fn get(path: &str) -> Result<String, Failure> {
    Ok(match path {
        "panel_opacity" => glass_prefs()?
            .1
            .opacity
            .map_or_else(|| "auto".into(), |v| v.to_string()),
        "bluetooth.audio_sink" => bluetooth::is_audio_sink_enabled().to_string(),
        _ if path.starts_with("desktop.") => {
            let d = open_desktop()?.1;
            match path {
                "desktop.icons" => d.show_content,
                "desktop.trash" => d.show_trash,
                "desktop.drives" => d.show_mounted_drives,
                _ => return Err(Failure::new("ORB-P20", path)),
            }
            .to_string()
        }
        _ if path.starts_with("wallpaper.") => {
            let w = Wallpaper::open()?.live;
            match path {
                "wallpaper.source" => w.source.as_ref().map_or_else(
                    || "none".into(),
                    |s| wallpaper::path_of(s).display().to_string(),
                ),
                "wallpaper.fps" => w.fps.to_string(),
                "wallpaper.render_scale" => w.render_scale.to_string(),
                "wallpaper.pause_on_battery" => w.pause_on_battery.to_string(),
                "wallpaper.pause_when_fullscreen" => w.pause_when_fullscreen.to_string(),
                _ => return Err(Failure::new("ORB-P20", path)),
            }
        }
        _ => return Err(Failure::new("ORB-P20", path)),
    })
}

/// Without the wallpaper service nothing would play, so say so instead.
fn save_wallpaper<T: serde::Serialize>(w: &Wallpaper, key: &str, value: T) -> Result<(), Failure> {
    if !wallpaper::installed() {
        return Err(Failure::new("ORB-P28", ""));
    }
    w.save(key, value)
}

/// Change the value at `path`. `glass` is whether liquid glass is on.
pub fn set(path: &str, text: &str, glass: bool) -> Result<(), Failure> {
    match path {
        "panel_opacity" => {
            let value = match text {
                "auto" => None,
                _ => Some(number(path, text, crate::app::PANEL_OPACITY_RANGE)?),
            };
            let (file, mut prefs) = glass_prefs()?;
            theme_alpha::pin(&mut prefs, Some(&file), glass, value).map_err(glass_failure)
        }
        "bluetooth.audio_sink" => bluetooth::set_audio_sink_enabled(on_off(path, text)?)
            .map_err(|e| Failure::new("ORB-P19", e)),
        _ if path.starts_with("desktop.") => {
            let on = on_off(path, text)?;
            let (file, mut d) = open_desktop()?;
            match path {
                "desktop.icons" => d.show_content = on,
                "desktop.trash" => d.show_trash = on,
                "desktop.drives" => d.show_mounted_drives = on,
                _ => return Err(Failure::new("ORB-P20", path)),
            }
            desktop::save(&file, &d).map_err(|e| {
                Failure::new(
                    "ORB-P18",
                    format!("{}/{}: {e}", desktop::FILES_ID, desktop::KEY),
                )
            })
        }
        _ if path.starts_with("wallpaper.") => {
            let w = Wallpaper::open()?;
            match path {
                "wallpaper.source" => {
                    save_wallpaper(&w, live::SOURCE, wallpaper::source_from(text)?)
                }
                "wallpaper.fps" => {
                    let fps = text
                        .parse::<u32>()
                        .ok()
                        .filter(|v| (1..=144).contains(v))
                        .ok_or_else(|| bad(path, "a whole number from 1 to 144"))?;
                    save_wallpaper(&w, live::FPS, fps)
                }
                "wallpaper.render_scale" => {
                    let scale = number(path, text, (0.25, 1.0))?;
                    save_wallpaper(&w, live::RENDER_SCALE, scale as f32)
                }
                "wallpaper.pause_on_battery" => {
                    save_wallpaper(&w, live::PAUSE_ON_BATTERY, on_off(path, text)?)
                }
                "wallpaper.pause_when_fullscreen" => {
                    save_wallpaper(&w, live::PAUSE_WHEN_FULLSCREEN, on_off(path, text)?)
                }
                _ => Err(Failure::new("ORB-P20", path)),
            }
        }
        _ => Err(Failure::new("ORB-P20", path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_values_are_refused_before_anything_is_saved() {
        for (path, text) in [
            ("panel_opacity", "1.5"),
            ("panel_opacity", "NaN"),
            ("desktop.icons", "maybe"),
            ("bluetooth.audio_sink", "1"),
            ("wallpaper.fps", "0"),
            ("wallpaper.fps", "30.5"),
            ("wallpaper.render_scale", "0.1"),
        ] {
            assert_eq!(set(path, text, true).unwrap_err().code, "ORB-P21", "{path}");
        }
        assert_eq!(
            set("wallpaper.source", "/nowhere/clip.mp4", true)
                .unwrap_err()
                .code,
            "ORB-P30"
        );
        assert_eq!(set("desktop.nope", "on", true).unwrap_err().code, "ORB-P20");
        assert_eq!(get("nope").unwrap_err().code, "ORB-P20");
    }
}
