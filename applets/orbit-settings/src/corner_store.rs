// SPDX-License-Identifier: GPL-3.0-only

//! Saving corner radii, for the window and the command line alike. The
//! Corners applet follows the same files, so a change from any of the three
//! shows up in the others.

use crate::failure::Failure;
use cosmic::{
    cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry},
    cosmic_theme::CornerRadii,
};
use orbit_applet_corners::config::{
    APPLET_CONFIG_ID, BarCorners, CornersConfig, DEFAULT_RADIUS, THEME_CONFIG_IDS, Target,
    ThemeCorners, from_slider, set_token, slider_pos, token,
};
use tracing::error;

pub struct CornerStore {
    bars: [Option<Config>; 2],
    themes: Vec<(&'static str, Config)>,
    pins: Option<Config>,
}

/// The saved pins. Reading them never needs an Orbit session.
pub fn saved_pins() -> CornersConfig {
    let mut pins = CornersConfig::default();
    if let Ok(file) = Config::new(APPLET_CONFIG_ID, CornersConfig::VERSION) {
        pins.refresh(&file);
    }
    pins
}

impl CornerStore {
    /// Opens what it can. The first problem goes into `failure`.
    pub fn open(failure: &mut Option<Failure>) -> Self {
        let mut open = |id: &'static str, version, code| match Config::new(id, version) {
            Ok(file) => Some(file),
            Err(err) => {
                error!(?err, id, "Failed to open corner settings");
                failure.get_or_insert(Failure::new(code, format!("{id}: {err}")));
                None
            }
        };
        Self {
            bars: Target::BARS
                .map(|t| open(t.bar_config_id().unwrap(), BarCorners::VERSION, "ORB-P14")),
            themes: THEME_CONFIG_IDS
                .into_iter()
                .filter_map(|id| Some((id, open(id, ThemeCorners::VERSION, "ORB-P13")?)))
                .collect(),
            pins: open(APPLET_CONFIG_ID, CornersConfig::VERSION, "ORB-P15"),
        }
    }

    /// The radii in use, by `Target::index()`.
    pub fn radii(&self, dark: bool) -> [u32; 7] {
        let theme_id = THEME_CONFIG_IDS[usize::from(!dark)];
        let tokens = self
            .themes
            .iter()
            .find(|(id, _)| *id == theme_id)
            .and_then(|(_, file)| file.get::<CornerRadii>("corner_radii").ok());
        Target::ALL.map(|t| match Target::BARS.iter().position(|b| *b == t) {
            Some(i) => self.bars[i].as_ref().map_or(DEFAULT_RADIUS, |file| {
                BarCorners::get_entry(file)
                    .unwrap_or_else(|(_, c)| c)
                    .border_radius
            }),
            None => tokens
                .and_then(|radii| token(&radii, t))
                .unwrap_or(DEFAULT_RADIUS),
        })
    }

    /// Pin `target` to a radius and apply it, or with `None` hand it back to
    /// Roundness, which leaves the radius alone until Roundness next changes.
    pub fn set(&self, target: Target, value: Option<u32>) -> Result<(), Failure> {
        let mut failure = None;

        // The pin goes first: the Corners applet checks it as soon as the
        // radius changes, and puts back anything that doesn't match.
        if let Some(file) = self.pins.as_ref()
            && let Err(err) = CornersConfig::default().save_pin(file, target, value)
        {
            error!(?err, "Failed to save corner pins");
            failure = Some(Failure::new(
                "ORB-P15",
                format!("{APPLET_CONFIG_ID}: {err}"),
            ));
        }
        let Some(value) = value else {
            return failure.map_or(Ok(()), Err);
        };

        if let Some(i) = Target::BARS.iter().position(|t| *t == target) {
            if let Some(file) = self.bars[i].as_ref()
                && let Err(err) = file.set("border_radius", value)
            {
                error!(?err, ?target, "Failed to write border_radius");
                failure.get_or_insert(Failure::new(
                    "ORB-P14",
                    format!("{}: {err}", target.bar_config_id().unwrap_or("?")),
                ));
            }
        } else {
            for (id, file) in &self.themes {
                let result = file
                    .get::<CornerRadii>("corner_radii")
                    .and_then(|mut radii| {
                        let before = radii;
                        set_token(&mut radii, target, value);
                        if radii == before {
                            Ok(())
                        } else {
                            file.set("corner_radii", radii)
                        }
                    });
                if let Err(err) = result {
                    error!(?err, id, "Failed to write corner_radii");
                    failure.get_or_insert(Failure::new("ORB-P13", format!("{id}: {err}")));
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Make the pins match `wanted`, touching only what differs.
    pub fn apply(&self, wanted: &CornersConfig) -> Result<(), Failure> {
        let mut now = CornersConfig::default();
        if let Some(file) = self.pins.as_ref() {
            now.refresh(file);
        }
        let (dark, light) = (self.radii(true), self.radii(false));
        let mut first = None;
        for t in Target::ALL {
            // A file can hold any number; keep to what the sliders allow.
            let value = wanted.pin(t).map(|v| from_slider(t, slider_pos(v)));
            let shown = value.is_none_or(|v| v == dark[t.index()] && v == light[t.index()]);
            if (value != now.pin(t) || !shown)
                && let Err(e) = self.set(t, value)
            {
                first.get_or_insert(e);
            }
        }
        first.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_reaches_the_pin_the_bar_and_every_theme() {
        let dir = std::env::temp_dir().join(format!("orbit-store-{}", std::process::id()));
        let open = |id: &str, v| Config::with_custom_path(id, v, dir.clone()).unwrap();
        let store = CornerStore {
            bars: Target::BARS.map(|t| Some(open(t.bar_config_id().unwrap(), BarCorners::VERSION))),
            themes: THEME_CONFIG_IDS
                .map(|id| (id, open(id, ThemeCorners::VERSION)))
                .into(),
            pins: Some(open(APPLET_CONFIG_ID, CornersConfig::VERSION)),
        };
        for (_, file) in &store.themes {
            file.set("corner_radii", CornerRadii::default()).unwrap();
        }
        let pins = || {
            let mut pins = CornersConfig::default();
            pins.refresh(store.pins.as_ref().unwrap());
            pins
        };

        store.set(Target::Dock, Some(14)).unwrap();
        store.set(Target::Windows, Some(20)).unwrap();
        assert_eq!(pins().pin(Target::Dock), Some(14));
        assert_eq!(pins().pin(Target::Windows), Some(20));
        for dark in [true, false] {
            assert_eq!(store.radii(dark)[Target::Dock.index()], 14);
            assert_eq!(store.radii(dark)[Target::Windows.index()], 20);
        }
        for (_, file) in &store.themes {
            let radii = file.get::<CornerRadii>("corner_radii").unwrap();
            assert_eq!(token(&radii, Target::Windows), Some(20));
        }

        // Handing back keeps the radius; a number off the slider is brought in.
        let mut wanted = pins();
        wanted.set_pin(Target::Dock, None);
        wanted.set_pin(Target::Windows, Some(500));
        store.apply(&wanted).unwrap();
        assert_eq!(pins().pin(Target::Dock), None);
        assert_eq!(store.radii(true)[Target::Dock.index()], 14);
        assert_eq!(pins().pin(Target::Windows), Some(32));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
