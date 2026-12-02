// SPDX-License-Identifier: MPL-2.0

//! Orbit: `orbit-wallpaper`, command line control for live wallpapers.

#[path = "live/config.rs"]
#[allow(dead_code)]
mod config;

use config::{LiveConfig, LiveError, LiveSource};
use cosmic_config::{ConfigGet, ConfigSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "Usage: orbit-wallpaper <command>

Commands:
  shader <file|name>   Play a shader. A name picks a bundled shader.
  video <file>         Loop a video, without sound. Needs mpv installed.
  off                  Show the static wallpaper only.
  list                 List the bundled shaders.
  status               Show the current settings and any problem.
  fps <1-144>          Frames per second for shaders (default 30).
  scale <0.25-1>       Share of the display's pixels shaders draw (default 0.5).
  battery <on|off>     Pause on battery (default on).
  fullscreen <on|off>  Pause behind fullscreen windows (default on).

The static wallpaper is still set in COSMIC Settings, and shows under the
live one.";

/// A failure in the shape Orbit uses everywhere: headline, what to try, then
/// the code and detail.
struct Failure {
    headline: &'static str,
    advice: String,
    code: &'static str,
    detail: String,
}

fn fail(failure: Failure) -> ExitCode {
    eprintln!(
        "{}\n{}\n\nError code: {}\n{}",
        failure.headline, failure.advice, failure.code, failure.detail
    );
    ExitCode::from(1)
}

fn shader_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    if let Some(home) = data_home {
        dirs.push(home.join("orbit-wallpaper/shaders"));
    }
    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    dirs.extend(
        data_dirs
            .split(':')
            .map(|d| Path::new(d).join("orbit-wallpaper/shaders")),
    );
    dirs
}

fn bundled() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    for dir in shader_dirs() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            if path.extension().is_some_and(|e| e == "glsl" || e == "frag")
                && let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned())
                && !found.iter().any(|(n, _)| *n == name)
            {
                found.push((name, path));
            }
        }
    }
    found
}

fn on_off(value: Option<&str>) -> Option<bool> {
    match value? {
        "on" | "true" | "yes" => Some(true),
        "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str);
    let value = args.get(1).map(String::as_str);

    if matches!(command, None | Some("-h" | "--help" | "help")) {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if command == Some("list") {
        for (name, path) in bundled() {
            println!("{name}\t{}", path.display());
        }
        return ExitCode::SUCCESS;
    }

    let config = match config::config() {
        Ok(config) => config,
        Err(err) => {
            return fail(Failure {
                headline: "Settings couldn't be opened",
                advice: "orbit-wallpaper keeps its settings in ~/.config/cosmic. Check that the folder exists and belongs to you.".into(),
                code: "ORB-L10",
                detail: err.to_string(),
            });
        }
    };

    let result = match command {
        Some("status") => {
            let live = LiveConfig::load(&config);
            match &live.source {
                Some(LiveSource::Shader(path) | LiveSource::Video(path)) => {
                    println!("Playing: {}", path.display())
                }
                None => println!("Playing: nothing (static wallpaper only)"),
            }
            println!("Frames per second: {}", live.fps);
            println!("Render scale: {}", live.render_scale);
            println!(
                "Pause on battery: {}",
                if live.pause_on_battery { "on" } else { "off" }
            );
            println!(
                "Pause behind fullscreen windows: {}",
                if live.pause_when_fullscreen {
                    "on"
                } else {
                    "off"
                }
            );
            let error = config::state().ok().and_then(|s| {
                s.get::<Option<LiveError>>(config::LAST_ERROR)
                    .ok()
                    .flatten()
            });
            if let Some(error) = error {
                println!("\nLast problem ({}):\n{}", error.code, error.detail);
            }
            return ExitCode::SUCCESS;
        }
        Some("off") => config.set::<Option<LiveSource>>(config::SOURCE, None),
        Some("shader") => {
            let Some(value) = value else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            let path = bundled()
                .into_iter()
                .find(|(name, _)| name == value)
                .map(|(_, path)| path)
                .unwrap_or_else(|| PathBuf::from(value));
            let path = match std::fs::canonicalize(&path) {
                Ok(path) if path.is_file() => path,
                _ => {
                    return fail(Failure {
                        headline: "Shader not found",
                        advice: format!(
                            "There's no file at {value} and no bundled shader with that name. Run orbit-wallpaper list to see the bundled ones."
                        ),
                        code: "ORB-L11",
                        detail: format!("path: {}", path.display()),
                    });
                }
            };
            config.set(config::SOURCE, Some(LiveSource::Shader(path)))
        }
        Some("video") => {
            let Some(value) = value else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            match std::fs::canonicalize(value) {
                Ok(path) if path.is_file() => {
                    config.set(config::SOURCE, Some(LiveSource::Video(path)))
                }
                _ => {
                    return fail(Failure {
                        headline: "Video not found",
                        advice: format!(
                            "There's no file at {value}. Check the path, and put quotes around it if it has spaces."
                        ),
                        code: "ORB-L13",
                        detail: format!("path: {value}"),
                    });
                }
            }
        }
        Some("fps") => match value
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|v| (1..=144).contains(v))
        {
            Some(fps) => config.set(config::FPS, fps),
            None => return ExitCode::from(2),
        },
        Some("scale") => match value
            .and_then(|v| v.parse::<f32>().ok())
            .filter(|v| (0.25..=1.0).contains(v))
        {
            Some(scale) => config.set(config::RENDER_SCALE, scale),
            None => return ExitCode::from(2),
        },
        Some("battery") => match on_off(value) {
            Some(on) => config.set(config::PAUSE_ON_BATTERY, on),
            None => return ExitCode::from(2),
        },
        Some("fullscreen") => match on_off(value) {
            Some(on) => config.set(config::PAUSE_WHEN_FULLSCREEN, on),
            None => return ExitCode::from(2),
        },
        Some(_) | None => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => fail(Failure {
            headline: "The setting wasn't saved",
            advice: "Check that ~/.config/cosmic belongs to you and the disk isn't full, then try again.".into(),
            code: "ORB-L12",
            detail: err.to_string(),
        }),
    }
}
