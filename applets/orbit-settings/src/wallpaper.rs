// SPDX-License-Identifier: GPL-3.0-only

//! Live wallpapers. The wallpaper service owns these settings and Orbit
//! Settings uses its files directly, so the two can't drift apart.

#[path = "../../../wallpaper/src/live/config.rs"]
#[allow(dead_code)]
pub mod config;
#[path = "../../../wallpaper/src/live/shaders.rs"]
mod shaders;

use crate::failure::Failure;
use config::{LiveConfig, LiveError, LiveSource};
use cosmic::cosmic_config::{Config, ConfigGet};
use std::path::{Path, PathBuf};

/// What a new version of the service adds shows as ORB-L05 and its detail.
const LIVE_CODES: [&str; 8] = [
    "ORB-L01", "ORB-L02", "ORB-L03", "ORB-L04", "ORB-L05", "ORB-L06", "ORB-L07", "ORB-L08",
];

pub struct Wallpaper {
    pub writer: Option<Config>,
    state: Option<Config>,
    pub live: LiveConfig,
    /// What the service last said went wrong.
    pub failure: Option<Failure>,
    /// Installed shaders, plus the user's own file when one is playing.
    /// Entry 0 of `names` is "nothing", so sources start at index 1.
    sources: Vec<LiveSource>,
    pub names: Vec<String>,
}

impl Wallpaper {
    pub fn closed() -> Self {
        Self {
            writer: None,
            state: None,
            live: LiveConfig::default(),
            failure: None,
            sources: Vec::new(),
            names: Vec::new(),
        }
    }

    pub fn open() -> Result<Self, Failure> {
        let writer = config::config()
            .map_err(|err| Failure::new("ORB-P25", format!("{}: {err}", config::NAME)))?;
        let mut out = Self {
            writer: Some(writer),
            state: config::state().ok(),
            ..Self::closed()
        };
        out.refresh();
        Ok(out)
    }

    /// Read the settings and the service's last problem again.
    pub fn refresh(&mut self) {
        let Some(writer) = self.writer.as_ref() else {
            return;
        };
        self.live = LiveConfig::load(writer);
        self.failure = self
            .state
            .as_ref()
            .and_then(|s| s.get::<Option<LiveError>>(config::LAST_ERROR).ok())
            .flatten()
            .filter(|_| self.live.source.is_some())
            .map(|e| as_failure(&e));
        self.list();
    }

    fn list(&mut self) {
        let mut found: Vec<(String, LiveSource)> = shaders::bundled()
            .into_iter()
            .map(|(name, path)| (title(&name), LiveSource::Shader(path)))
            .collect();
        if let Some(playing) = &self.live.source
            && !found.iter().any(|(_, s)| s == playing)
        {
            found.push((file_name(path_of(playing)), playing.clone()));
        }
        self.names = std::iter::once(crate::fl!("wallpaper-none"))
            .chain(found.iter().map(|(name, _)| name.clone()))
            .collect();
        self.sources = found.into_iter().map(|(_, s)| s).collect();
    }

    /// The entry of `names` that's playing.
    pub fn selected(&self) -> usize {
        self.live
            .source
            .as_ref()
            .and_then(|playing| self.sources.iter().position(|s| s == playing))
            .map_or(0, |i| i + 1)
    }

    pub fn source_at(&self, index: usize) -> Option<LiveSource> {
        index
            .checked_sub(1)
            .and_then(|i| self.sources.get(i).cloned())
    }

    pub fn save<T: serde::Serialize>(&self, key: &str, value: T) -> Result<(), Failure> {
        use cosmic::cosmic_config::ConfigSet;
        let Some(writer) = self.writer.as_ref() else {
            return Ok(());
        };
        writer
            .set(key, value)
            .map_err(|err| Failure::new("ORB-P26", format!("{}/{key}: {err}", config::NAME)))
    }
}

/// The wallpaper part is installed next to Orbit Settings, or on its own in
/// `~/.local/bin`.
pub fn installed() -> bool {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin"));
    beside
        .into_iter()
        .chain(own)
        .any(|dir| dir.join("orbit-wallpaper").is_file())
}

fn as_failure(error: &LiveError) -> Failure {
    let code = LIVE_CODES.iter().find(|c| **c == error.code);
    match code {
        Some(code) => Failure::new(code, &error.detail),
        None => Failure::new("ORB-L05", format!("{}: {}", error.code, error.detail)),
    }
}

pub fn path_of(source: &LiveSource) -> &Path {
    match source {
        LiveSource::Shader(path) | LiveSource::Video(path) => path,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// What to play, as typed: `none`, an installed shader's name, or a file.
pub fn source_from(text: &str) -> Result<Option<LiveSource>, Failure> {
    if matches!(text, "none" | "off") {
        return Ok(None);
    }
    if let Some((_, path)) = shaders::bundled().into_iter().find(|(n, _)| n == text) {
        return Ok(Some(LiveSource::Shader(path)));
    }
    let path = std::fs::canonicalize(text)
        .ok()
        .filter(|p| p.is_file())
        .ok_or_else(|| Failure::new("ORB-P30", text))?;
    let shader = path.extension().is_some_and(|e| e == "glsl" || e == "frag");
    Ok(Some(if shader {
        LiveSource::Shader(path)
    } else {
        LiveSource::Video(path)
    }))
}

/// `drift` reads as `Drift`.
fn title(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Ask for a file. `None` when the user closed the picker.
pub async fn choose(video: bool) -> Result<Option<LiveSource>, String> {
    use cosmic::dialog::file_chooser::{Error, FileFilter, open};
    let (label, filter) = if video {
        let label = crate::fl!("wallpaper-filter-video");
        (label.clone(), FileFilter::new(&label).mimetype("video/*"))
    } else {
        let label = crate::fl!("wallpaper-filter-shader");
        (
            label.clone(),
            FileFilter::new(&label).glob("*.glsl").glob("*.frag"),
        )
    };
    let dialog = open::Dialog::new().title(label).filter(filter);
    match dialog.open_file().await {
        Ok(response) => match response.url().to_file_path() {
            Ok(path) if video => Ok(Some(LiveSource::Video(path))),
            Ok(path) => Ok(Some(LiveSource::Shader(path))),
            Err(()) => Err(format!("not a local file: {}", response.url().scheme())),
        },
        Err(Error::Cancelled) => Ok(None),
        Err(err) => Err(format!("{err:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_playing_file_of_the_users_own_is_listed_and_selected() {
        crate::localize::localize();
        let mut w = Wallpaper::closed();
        w.list();
        assert_eq!(w.selected(), 0);
        assert_eq!(w.source_at(0), None);

        let own = LiveSource::Video("/nowhere/clip.mp4".into());
        w.live.source = Some(own.clone());
        w.list();
        assert_eq!(w.names.last().unwrap(), "clip.mp4");
        assert_eq!(w.selected(), w.names.len() - 1);
        assert_eq!(w.source_at(w.selected()), Some(own));
        assert_eq!(w.source_at(99), None);
    }

    #[test]
    fn service_problems_keep_their_code() {
        let error = |code: &str| LiveError {
            code: code.into(),
            detail: "x".into(),
        };
        assert_eq!(as_failure(&error("ORB-L08")).code, "ORB-L08");
        let newer = as_failure(&error("ORB-L99"));
        assert_eq!(newer.code, "ORB-L05");
        assert!(newer.detail.contains("ORB-L99"));
    }

    #[test]
    fn shader_names_read_as_titles() {
        assert_eq!(title("drift"), "Drift");
        assert_eq!(title(""), "");
    }
}
