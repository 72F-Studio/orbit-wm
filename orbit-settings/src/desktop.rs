// SPDX-License-Identifier: GPL-3.0-only

//! Desktop icons. COSMIC Files draws the desktop and owns this setting; Orbit
//! Settings only flips it, so the change also shows in COSMIC Files' own
//! desktop view options.

use cosmic::cosmic_config::{Config, ConfigGet, ConfigSet};
use serde::{Deserialize, Serialize};

pub const FILES_ID: &str = "com.system76.CosmicFiles";
pub const FILES_VERSION: u64 = 1;
pub const KEY: &str = "desktop";

/// Mirrors COSMIC Files' `DesktopConfig`. Every field is kept and written
/// back as read, so its icon size and spacing are never lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct FilesDesktop {
    pub grid_spacing: u16,
    pub icon_size: u16,
    pub show_content: bool,
    pub show_mounted_drives: bool,
    pub show_trash: bool,
}

impl Default for FilesDesktop {
    /// COSMIC Files' own defaults.
    fn default() -> Self {
        Self {
            grid_spacing: 100,
            icon_size: 100,
            show_content: true,
            show_mounted_drives: false,
            show_trash: false,
        }
    }
}

pub fn open() -> Result<(Config, FilesDesktop), cosmic::cosmic_config::Error> {
    let helper = Config::new(FILES_ID, FILES_VERSION)?;
    // A missing key is a fresh install: COSMIC Files' defaults apply.
    let desktop = helper.get::<FilesDesktop>(KEY).unwrap_or_default();
    Ok((helper, desktop))
}

pub fn save(helper: &Config, desktop: &FilesDesktop) -> Result<(), cosmic::cosmic_config::Error> {
    helper.set(KEY, desktop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cosmic_files_ron_and_keeps_unknown_defaults() {
        let d: FilesDesktop = ron::from_str("(show_content: false, icon_size: 80)").unwrap();
        assert!(!d.show_content);
        assert_eq!(d.icon_size, 80);
        assert_eq!(d.grid_spacing, 100);
    }
}
