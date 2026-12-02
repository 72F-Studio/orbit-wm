// SPDX-License-Identifier: MPL-2.0

//! Orbit: the shaders installed on this computer, by name. Used by
//! `orbit-wallpaper` and by Orbit Settings.

use std::path::{Path, PathBuf};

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

/// Name and path of every installed shader. The user's own folder wins.
pub fn bundled() -> Vec<(String, PathBuf)> {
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
