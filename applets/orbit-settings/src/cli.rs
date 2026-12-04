// SPDX-License-Identifier: GPL-3.0-only

//! `orbit-settings <command>`: every Orbit setting from a terminal. Reading
//! works anywhere. Changing anything needs a running Orbit session, the same
//! as the window.

use crate::{extras, failure::Failure, fl, presets::Preset, profile, rules::RuleKind, session};
use cosmic::cosmic_config::{Config, ConfigGet, CosmicConfigEntry};
use cosmic_comp_config::{CosmicCompConfig, LiquidGlassConfig};
use std::io::{Read, Write};

const USAGE: &str = "\
Usage: orbit-settings [COMMAND]

With no command, opens the Orbit Settings window.

Commands:
  list [PREFIX]        Every setting and its value, or those under PREFIX
  get PATH             One value, for example: get scrolling.swipe_glide
  set PATH VALUE       Change one value, for example: set effects.animation_speed 1.5
  reset KEY|all        Put a key (scrolling, liquid_glass, effects, tiling_engine, corners) back to Orbit's defaults
                       Rules for single apps are kept
  preset [NAME]        Apply a starting point (calm, fast, laptop), or list them
  add-rule KIND APP VALUE
                       Give an app its own width, opacity or blur, for example:
                       add-rule width org.gnome.Nautilus 0.5
  remove-rule KIND APP Remove that rule. For blur, the app '*' means all windows
  export [FILE]        Write the settings to FILE as RON, or to standard output.
                       Panel opacity, desktop, Bluetooth and wallpaper stay out
  import FILE          Read settings from FILE (or - for standard input); keys it leaves out are kept
  help                 This text
  version              The version

Words that aren't JSON are taken as text, so enum values need no quotes:
  orbit-settings set effects.window_animation Fade

Corners take 0 to 32, or auto to follow Roundness in COSMIC Settings. The
dock, panel and buttons also take pill:
  orbit-settings set corners.dock 14

Panel opacity takes 0 to 1, or auto for the theme's own. A wallpaper is none,
an installed shader's name, or a video or shader file:
  orbit-settings set panel_opacity 0.7
  orbit-settings set wallpaper.source drift
";

/// Runs a command and returns the process exit code: 0 done, 1 failed,
/// 2 the command was wrong.
pub fn run(args: &[String]) -> i32 {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["help" | "--help" | "-h"] => {
            out(USAGE.trim_end());
            0
        }
        ["version" | "--version" | "-V"] => {
            out(&format!("orbit-settings {}", crate::VERSION));
            0
        }
        ["list"] => list(None),
        ["list", prefix] => list(Some(prefix)),
        ["get", path] => get(path),
        ["set", path, value] if extras::PATHS.contains(path) => {
            write(|config| Ok(extras::set(path, value, glass_on(config))?))
        }
        ["set", path, value] => write(|config| profile::set(config, path, value)),
        ["preset"] => {
            for p in Preset::ALL {
                out(&format!("{:8}{}", p.name(), p.note()));
            }
            0
        }
        ["preset", name] => match Preset::ALL.into_iter().find(|p| p.name() == *name) {
            Some(preset) => edit(|c| {
                preset.apply(c);
                Ok(())
            }),
            None => report_failure(&Failure::new("ORB-P20", format!("preset {name}"))),
        },
        ["add-rule", kind, app, value] => add_rule(kind, app, value),
        ["remove-rule", kind, app] => {
            let Some(kind) = RuleKind::from_name(kind) else {
                return bad_kind(kind);
            };
            edit(|c| {
                if kind.remove(&mut c.scrolling, &mut c.liquid_glass, app.trim()) {
                    Ok(())
                } else {
                    Err(Failure::new("ORB-P29", app).into())
                }
            })
        }
        ["reset", key] => reset(key),
        ["export"] => export(None),
        ["export", file] => export(Some(file)),
        ["import", file] => import(file),
        _ => {
            eprint!("{USAGE}");
            2
        }
    }
}

fn glass_on(config: &Config) -> bool {
    config
        .get::<LiquidGlassConfig>("liquid_glass")
        .unwrap_or_default()
        .enabled
}

/// Change the compositor's settings the way the window does, saving only the
/// keys that changed.
fn edit(change: impl FnOnce(&mut CosmicCompConfig) -> Result<(), profile::ProfileError>) -> i32 {
    write(|config| {
        let before = CosmicCompConfig::get_entry(config).unwrap_or_else(|(_, c)| c);
        let mut after = before.clone();
        change(&mut after)?;
        let changed = profile::Profile {
            scrolling: (after.scrolling != before.scrolling).then_some(after.scrolling),
            liquid_glass: (after.liquid_glass != before.liquid_glass).then_some(after.liquid_glass),
            effects: (after.effects != before.effects).then_some(after.effects),
            ..profile::Profile::default()
        };
        profile::apply(config, &changed).map(drop)
    })
}

fn bad_kind(kind: &str) -> i32 {
    report_failure(&Failure::new(
        "ORB-P21",
        format!("{kind}: expected width, opacity or blur"),
    ))
}

fn add_rule(kind: &str, app: &str, value: &str) -> i32 {
    let Some(rule) = RuleKind::from_name(kind) else {
        return bad_kind(kind);
    };
    let (min, max) = rule.range();
    let value = value
        .parse::<f64>()
        .ok()
        .filter(|v| (min..=max).contains(v));
    let app = app.trim();
    let (Some(value), false) = (value, app.is_empty()) else {
        return report_failure(&Failure::new(
            "ORB-P21",
            format!("{kind} rule: expected an app ID and {min} to {max}"),
        ));
    };
    edit(|c| {
        rule.add(&mut c.scrolling, &mut c.liquid_glass, app.to_owned(), value);
        Ok(())
    })
}

fn open() -> Result<Config, i32> {
    profile::open().map_err(|e| report(&e))
}

fn list(prefix: Option<&str>) -> i32 {
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    let mut leaves = Vec::new();
    profile::flatten("", &profile::tree(&profile::current(&config)), &mut leaves);
    for path in extras::PATHS {
        match extras::get(path) {
            Ok(value) => leaves.push((path.to_owned(), value)),
            Err(f) => return report_failure(&f),
        }
    }
    let width = leaves.iter().map(|(p, _)| p.len()).max().unwrap_or(0);
    let lines = leaves
        .iter()
        .filter(|(p, _)| prefix.is_none_or(|prefix| p.starts_with(prefix)))
        .map(|(path, value)| format!("{path:width$}  {value}"))
        .collect::<Vec<_>>();
    if lines.is_empty() {
        let path = prefix.unwrap_or_default().to_owned();
        return report(&profile::ProfileError::Unknown(path));
    }
    out(&lines.join("\n"));
    0
}

fn get(path: &str) -> i32 {
    if extras::PATHS.contains(&path) {
        return match extras::get(path) {
            Ok(value) => {
                out(&value);
                0
            }
            Err(f) => report_failure(&f),
        };
    }
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    match profile::get(&config, path) {
        Ok(value) => {
            out(&profile::show(path, &value));
            0
        }
        Err(e) => report(&e),
    }
}

/// Run a change only inside Orbit.
fn write(change: impl FnOnce(&Config) -> Result<(), profile::ProfileError>) -> i32 {
    if let Err(failure) = session::check() {
        return report_failure(&failure);
    }
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    let glass = glass_on(&config);
    if let Err(e) = change(&config) {
        return report(&e);
    }
    // Panel opacity follows the glass switch, as it does in the window.
    let now = glass_on(&config);
    if now != glass
        && let Err(f) = extras::glass_switched(now)
    {
        return report_failure(&f);
    }
    0
}

fn reset(key: &str) -> i32 {
    let defaults = profile::defaults();
    let target = if key == "all" {
        defaults
    } else if profile::KEYS.contains(&key) {
        profile::only(&defaults, key)
    } else {
        return report(&profile::ProfileError::Unknown(key.to_owned()));
    };
    write(|config| {
        // App rules are the user's list, not a look: keep them, as the
        // window's reset does.
        let now = CosmicCompConfig::get_entry(config).unwrap_or_else(|(_, c)| c);
        let mut target = target;
        if let Some(s) = target.scrolling.as_mut() {
            s.width_rules = now.scrolling.width_rules;
            s.opacity_rules = now.scrolling.opacity_rules;
        }
        if let Some(g) = target.liquid_glass.as_mut() {
            g.force_rules = now.liquid_glass.force_rules;
        }
        profile::apply(config, &target).map(drop)
    })
}

fn export(file: Option<&str>) -> i32 {
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    let text = match profile::export(&config) {
        Ok(t) => t,
        Err(e) => return report(&e),
    };
    match file {
        None | Some("-") => {
            out(&text);
            0
        }
        Some(file) => match std::fs::write(file, format!("{text}\n")) {
            Ok(()) => 0,
            Err(e) => report(&profile::ProfileError::WriteFile(format!("{file}: {e}"))),
        },
    }
}

fn import(file: &str) -> i32 {
    let text = if file == "-" {
        let mut text = String::new();
        std::io::stdin().read_to_string(&mut text).map(|_| text)
    } else {
        std::fs::read_to_string(file)
    };
    let text = match text {
        Ok(t) => t,
        Err(e) => return report(&profile::ProfileError::BadFile(format!("{file}: {e}"))),
    };
    let parsed = match profile::parse(&text) {
        Ok(p) => p,
        Err(e) => return report(&e),
    };
    write(|config| {
        let saved = profile::apply(config, &parsed)?;
        eprintln!("{}", plain(fl!("cli-imported", keys = saved.join(", "))));
        Ok(())
    })
}

/// Print to standard output. A closed pipe (`| head`) isn't an error.
fn out(text: &str) {
    let _ = writeln!(std::io::stdout().lock(), "{text}");
}

/// Fluent wraps arguments in Unicode isolation marks, which a terminal
/// shows as stray characters.
fn plain(text: String) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn report(error: &profile::ProfileError) -> i32 {
    report_failure(&Failure::new(error.code(), error.detail()))
}

/// The same shape as the window's error: headline, what to try, then the
/// code and redacted detail, and where to report it.
fn report_failure(failure: &Failure) -> i32 {
    let (headline, description, why) = failure.texts();
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{headline}");
    let _ = writeln!(err, "{description}");
    let _ = writeln!(err);
    let _ = writeln!(err, "{why}");
    let _ = writeln!(err, "{}", plain(fl!("error-code", code = failure.code)));
    if !failure.detail.is_empty() {
        let _ = writeln!(err, "{}", failure.detail);
    }
    1
}
