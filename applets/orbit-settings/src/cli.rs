// SPDX-License-Identifier: GPL-3.0-only

//! `orbit-settings <command>`: every Orbit setting from a terminal. Reading
//! works anywhere. Changing anything needs a running Orbit session, the same
//! as the window.

use crate::{failure::Failure, fl, profile, session};
use std::io::{Read, Write};

const USAGE: &str = "\
Usage: orbit-settings [COMMAND]

With no command, opens the Orbit Settings window.

Commands:
  list [PREFIX]        Every setting and its value, or those under PREFIX
  get PATH             One value, for example: get scrolling.swipe_glide
  set PATH VALUE       Change one value, for example: set effects.animation_speed 1.5
  reset KEY|all        Put a key (scrolling, liquid_glass, effects, tiling_engine) back to Orbit's defaults
  export [FILE]        Write every setting to FILE as RON, or to standard output
  import FILE          Read settings from FILE (or - for standard input); keys it leaves out are kept
  help                 This text
  version              The version

Words that aren't JSON are taken as text, so enum values need no quotes:
  orbit-settings set effects.window_animation Fade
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
        ["set", path, value] => write(|config| profile::set(config, path, value)),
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

fn open() -> Result<cosmic::cosmic_config::Config, i32> {
    profile::open().map_err(|e| report(&e))
}

fn list(prefix: Option<&str>) -> i32 {
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    let mut leaves = Vec::new();
    profile::flatten("", &profile::tree(&profile::current(&config)), &mut leaves);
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
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    match profile::get(&config, path) {
        Ok(value) => {
            out(&profile::show(&value));
            0
        }
        Err(e) => report(&e),
    }
}

/// Run a change only inside Orbit.
fn write(
    change: impl FnOnce(&cosmic::cosmic_config::Config) -> Result<(), profile::ProfileError>,
) -> i32 {
    if let Err(failure) = session::check() {
        return report_failure(&failure);
    }
    let config = match open() {
        Ok(c) => c,
        Err(code) => return code,
    };
    match change(&config) {
        Ok(()) => 0,
        Err(e) => report(&e),
    }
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
    write(|config| profile::apply(config, &target).map(drop))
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
