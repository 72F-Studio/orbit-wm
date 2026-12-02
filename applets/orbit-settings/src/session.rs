// SPDX-License-Identifier: GPL-3.0-only

//! Orbit Settings only changes anything inside a running Orbit session.
//!
//! Orbit's settings live in COSMIC's own config files, which the normal COSMIC
//! compositor also reads, so changing them from GNOME or a plain COSMIC login
//! would either do nothing or leak into that desktop. Three checks, each with
//! its own code:
//!
//! - `ORB-P01`: the desktop isn't COSMIC at all.
//! - `ORB-P02`: COSMIC, but neither Orbit's compositor is running nor
//!   `ORBIT_SESSION=1` is set: a normal COSMIC login.
//! - `ORB-P03`: `ORBIT_SESSION=1`, but Orbit's compositor isn't running. The
//!   session launcher falls back to stock COSMIC when Orbit's files are missing.
//!
//! Orbit's compositor running is what counts. `ORBIT_SESSION` only tells the
//! two failures apart: apps started from the launcher or dock get their
//! environment from the systemd user manager, which may not have it.

use crate::failure::Failure;
use std::path::{Path, PathBuf};

/// `Ok` inside a working Orbit session, otherwise why not.
pub fn check() -> Result<(), Failure> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let orbit = std::env::var("ORBIT_SESSION").ok();
    let expected = orbit_compositor_path();
    let running = running_compositors();
    decide(
        desktop.as_deref(),
        orbit.as_deref(),
        expected.as_deref(),
        &running,
    )
}

fn decide(
    desktop: Option<&str>,
    orbit_session: Option<&str>,
    expected: Option<&Path>,
    running: &[PathBuf],
) -> Result<(), Failure> {
    let is_cosmic = desktop.is_some_and(|d| d.split(':').any(|n| n.eq_ignore_ascii_case("COSMIC")));
    if !is_cosmic {
        return Err(Failure::new(
            "ORB-P01",
            format!("XDG_CURRENT_DESKTOP={}", desktop.unwrap_or("(unset)")),
        ));
    }
    if let Some(expected) = expected
        && running.iter().any(|p| p == expected)
    {
        return Ok(());
    }
    if orbit_session != Some("1") {
        return Err(Failure::new(
            "ORB-P02",
            format!("ORBIT_SESSION={}", orbit_session.unwrap_or("(unset)")),
        ));
    }
    let Some(expected) = expected else {
        return Err(Failure::new(
            "ORB-P03",
            "no data folder for Orbit's compositor",
        ));
    };
    let seen = if running.is_empty() {
        "none".to_owned()
    } else {
        running
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    Err(Failure::new(
        "ORB-P03",
        format!(
            "expected {}, running cosmic-comp: {seen}",
            expected.display()
        ),
    ))
}

/// Where `session/install.sh` puts Orbit's compositor.
fn orbit_compositor_path() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("orbit/prefix/bin/cosmic-comp"))
}

/// Executables of this user's running `cosmic-comp` processes.
fn running_compositors() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // Other users' processes can't be read, which is fine: the
        // compositor runs as this user.
        let Ok(exe) = std::fs::read_link(entry.path().join("exe")) else {
            continue;
        };
        // A binary replaced by a reinstall while running reads as deleted.
        let text = exe.to_string_lossy();
        let exe = PathBuf::from(text.strip_suffix(" (deleted)").unwrap_or(&text));
        if exe.file_name().is_some_and(|n| n == "cosmic-comp") && !found.contains(&exe) {
            found.push(exe);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORBIT: &str = "/home/u/.local/share/orbit/prefix/bin/cosmic-comp";

    fn run(
        desktop: Option<&str>,
        session: Option<&str>,
        running: &[&str],
    ) -> Result<(), &'static str> {
        let running: Vec<_> = running.iter().map(PathBuf::from).collect();
        decide(desktop, session, Some(Path::new(ORBIT)), &running).map_err(|f| f.code)
    }

    #[test]
    fn gnome_and_unset_desktops_are_refused() {
        assert_eq!(run(Some("GNOME"), Some("1"), &[ORBIT]), Err("ORB-P01"));
        assert_eq!(run(Some("ubuntu:GNOME"), None, &[]), Err("ORB-P01"));
        assert_eq!(run(None, Some("1"), &[ORBIT]), Err("ORB-P01"));
    }

    #[test]
    fn plain_cosmic_is_refused() {
        assert_eq!(
            run(Some("COSMIC"), None, &["/usr/bin/cosmic-comp"]),
            Err("ORB-P02")
        );
        assert_eq!(run(Some("COSMIC"), Some("0"), &[]), Err("ORB-P02"));
    }

    #[test]
    fn orbit_compositor_counts_without_the_variable() {
        // Apps launched from the dock get the systemd user environment,
        // which may not carry ORBIT_SESSION.
        assert_eq!(run(Some("COSMIC"), None, &[ORBIT]), Ok(()));
        assert_eq!(run(Some("COSMIC"), Some("0"), &[ORBIT]), Ok(()));
    }

    #[test]
    fn orbit_session_running_stock_compositor_is_refused() {
        assert_eq!(
            run(Some("COSMIC"), Some("1"), &["/usr/bin/cosmic-comp"]),
            Err("ORB-P03")
        );
        assert_eq!(run(Some("COSMIC"), Some("1"), &[]), Err("ORB-P03"));
    }

    #[test]
    fn orbit_session_with_orbit_compositor_is_allowed() {
        assert_eq!(run(Some("COSMIC"), Some("1"), &[ORBIT]), Ok(()));
        assert_eq!(
            run(Some("cosmic"), Some("1"), &["/usr/bin/cosmic-comp", ORBIT]),
            Ok(())
        );
    }
}
