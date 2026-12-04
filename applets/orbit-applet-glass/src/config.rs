// SPDX-License-Identifier: GPL-3.0-only

//! What the applet reads and writes.
//!
//! Most settings are the compositor's `liquid_glass` key in
//! `com.system76.CosmicComp`. This mirrors `LiquidGlassConfig` in Orbit's
//! cosmic-comp-config instead of depending on it, so field names, defaults and
//! ranges must match it. The compositor watches the key and redraws, so every
//! write shows up at once.
//!
//! Opacity isn't the compositor's: panels, menus and apps paint their own
//! background, at the alpha the theme gives frosted surfaces. See
//! `theme_alpha`.

use cosmic::cosmic_theme::AlphaMap;
use cosmic_config::{CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

pub const COMP_CONFIG_ID: &str = "com.system76.CosmicComp";
pub const KEY: &str = "liquid_glass";
pub const APPLET_CONFIG_ID: &str = "com.studio72f.OrbitGlass";

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct LiquidGlass {
    pub enabled: bool,
    pub bezel: f64,
    pub refraction: f64,
    pub chromatic: f64,
    pub blur: u8,
    pub falloff: f64,
    pub saturation: f64,
    pub brightness: f64,
    pub contrast: f64,
    pub grain: f64,
    pub rim: f64,
    pub stroke_width: f64,
    pub light_angle: f64,
    pub sheen: f64,
    pub glint: f64,
    pub force_rules: Vec<ForceGlassRule>,
    pub force_title_bars: bool,
    pub force_only_with_glass: bool,
}

/// Glass behind every window of one app. `*` matches every window without a
/// rule of its own.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ForceGlassRule {
    pub app_id: String,
    pub opacity: f64,
}

impl Default for ForceGlassRule {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            opacity: FORCE_DEFAULT_OPACITY,
        }
    }
}

/// The app ID that matches every window.
pub const ALL_WINDOWS: &str = "*";
/// Same range the compositor clamps to. Below 0.3 text gets hard to read.
pub const FORCE_OPACITY_RANGE: (f64, f64) = (0.3, 1.0);
pub const FORCE_DEFAULT_OPACITY: f64 = 0.85;

/// Snap a rule's opacity to whole percent inside its range.
pub fn snap_force_opacity(value: f64) -> f64 {
    let (min, max) = FORCE_OPACITY_RANGE;
    if !value.is_finite() {
        return FORCE_DEFAULT_OPACITY;
    }
    ((value * 100.0).round() / 100.0).clamp(min, max)
}

impl Default for LiquidGlass {
    fn default() -> Self {
        Self {
            enabled: false,
            bezel: 20.0,
            refraction: 16.0,
            chromatic: 0.04,
            blur: 2,
            falloff: 1.0,
            saturation: 1.15,
            brightness: 0.0,
            contrast: 1.0,
            grain: 0.02,
            rim: 0.6,
            stroke_width: 1.4,
            light_angle: -35.0,
            sheen: 0.35,
            glint: 0.45,
            force_rules: Vec::new(),
            force_title_bars: true,
            force_only_with_glass: false,
        }
    }
}

/// How a value reads in its label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Pixels,
    Percent,
    /// Shown as +/- percent around 0.
    SignedPercent,
    Degrees,
    Times,
    Steps,
}

/// One slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Knob {
    Bezel,
    Refraction,
    Falloff,
    Chromatic,
    Rim,
    StrokeWidth,
    LightAngle,
    Sheen,
    Glint,
    Blur,
    Opacity,
    Saturation,
    Brightness,
    Contrast,
    Grain,
}

impl Knob {
    /// Same ranges the compositor clamps to. Every value inside them was
    /// checked by eye, ends included.
    pub fn range(self) -> (f64, f64) {
        match self {
            Knob::Bezel => (6.0, 36.0),
            Knob::Refraction => (0.0, 30.0),
            Knob::Falloff => (0.5, 2.0),
            Knob::Chromatic => (0.0, 0.08),
            Knob::Rim => (0.0, 1.0),
            Knob::StrokeWidth => (0.6, 2.5),
            Knob::LightAngle => (-60.0, 60.0),
            Knob::Sheen => (0.0, 1.0),
            Knob::Glint => (0.0, 0.7),
            Knob::Blur => (0.0, 8.0),
            Knob::Opacity => (0.2, 0.95),
            Knob::Saturation => (1.0, 1.5),
            Knob::Brightness => (-0.2, 0.2),
            Knob::Contrast => (0.8, 1.3),
            Knob::Grain => (0.0, 0.06),
        }
    }

    pub fn step(self) -> f64 {
        match self {
            Knob::Bezel | Knob::Refraction | Knob::Blur | Knob::LightAngle => 1.0,
            Knob::StrokeWidth => 0.1,
            Knob::Chromatic | Knob::Grain => 0.005,
            _ => 0.01,
        }
    }

    fn unit(self) -> Unit {
        match self {
            Knob::Bezel | Knob::Refraction | Knob::StrokeWidth => Unit::Pixels,
            Knob::LightAngle => Unit::Degrees,
            Knob::Falloff | Knob::Saturation | Knob::Contrast => Unit::Times,
            Knob::Brightness => Unit::SignedPercent,
            Knob::Blur => Unit::Steps,
            _ => Unit::Percent,
        }
    }

    /// `None` for opacity, which lives in the theme.
    pub fn get(self, g: &LiquidGlass) -> Option<f64> {
        Some(match self {
            Knob::Bezel => g.bezel,
            Knob::Refraction => g.refraction,
            Knob::Falloff => g.falloff,
            Knob::Chromatic => g.chromatic,
            Knob::Rim => g.rim,
            Knob::StrokeWidth => g.stroke_width,
            Knob::LightAngle => g.light_angle,
            Knob::Sheen => g.sheen,
            Knob::Glint => g.glint,
            Knob::Blur => g.blur as f64,
            Knob::Saturation => g.saturation,
            Knob::Brightness => g.brightness,
            Knob::Contrast => g.contrast,
            Knob::Grain => g.grain,
            Knob::Opacity => return None,
        })
    }

    /// Clamped and snapped to the step, so the file holds tidy numbers.
    pub fn snap(self, value: f64) -> f64 {
        let (min, max) = self.range();
        if !value.is_finite() {
            return min;
        }
        let snapped = ((value / self.step()).round() * self.step()).clamp(min, max);
        // Rounding the step product leaves float noise like 0.35000000000000003.
        (snapped * 1000.0).round() / 1000.0
    }

    pub fn set(self, g: &mut LiquidGlass, value: f64) {
        let v = self.snap(value);
        match self {
            Knob::Bezel => g.bezel = v,
            Knob::Refraction => g.refraction = v,
            Knob::Falloff => g.falloff = v,
            Knob::Chromatic => g.chromatic = v,
            Knob::Rim => g.rim = v,
            Knob::StrokeWidth => g.stroke_width = v,
            Knob::LightAngle => g.light_angle = v,
            Knob::Sheen => g.sheen = v,
            Knob::Glint => g.glint = v,
            Knob::Blur => g.blur = v as u8,
            Knob::Saturation => g.saturation = v,
            Knob::Brightness => g.brightness = v,
            Knob::Contrast => g.contrast = v,
            Knob::Grain => g.grain = v,
            Knob::Opacity => {}
        }
    }

    /// What the value label shows.
    pub fn display(self, value: f64) -> String {
        match self.unit() {
            Unit::Pixels if self.step() < 1.0 => format!("{value:.1} px"),
            Unit::Pixels => format!("{} px", value.round() as i64),
            Unit::Percent => format!("{} %", (value * 100.0).round() as i64),
            Unit::SignedPercent => format!("{:+} %", (value * 100.0).round() as i64),
            Unit::Degrees => format!("{}°", value.round() as i64),
            Unit::Times => format!("{value:.2}×"),
            Unit::Steps if value < 0.5 => "Clear".to_string(),
            Unit::Steps => format!("{}", value.round() as i64),
        }
    }
}

/// The popup's collapsible groups, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Shape,
    Light,
    Material,
    /// Force rules, drawn by the app rather than as sliders.
    Windows,
}

impl Section {
    pub const ALL: [Section; 4] = [
        Section::Shape,
        Section::Light,
        Section::Material,
        Section::Windows,
    ];

    pub fn knobs(self) -> &'static [Knob] {
        match self {
            Section::Shape => &[Knob::Bezel, Knob::Refraction, Knob::Falloff, Knob::Chromatic],
            Section::Light => &[
                Knob::Rim,
                Knob::StrokeWidth,
                Knob::LightAngle,
                Knob::Sheen,
                Knob::Glint,
            ],
            Section::Material => &[
                Knob::Opacity,
                Knob::Blur,
                Knob::Saturation,
                Knob::Brightness,
                Knob::Contrast,
                Knob::Grain,
            ],
            Section::Windows => &[],
        }
    }

    /// Stable key stored in the applet's own config.
    pub fn key(self) -> &'static str {
        match self {
            Section::Shape => "shape",
            Section::Light => "light",
            Section::Material => "material",
            Section::Windows => "windows",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// Only the `liquid_glass` key, for watching. Writing it never touches the
/// compositor's other keys. The version matches `CosmicCompConfig`'s.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, CosmicConfigEntry)]
#[version = 1]
pub struct CompGlass {
    pub liquid_glass: LiquidGlass,
}

/// Only `alpha_map` of a theme builder, for watching. The version matches
/// `ThemeBuilder::VERSION` (checked in a test).
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize, Serialize, CosmicConfigEntry)]
#[version = 2]
pub struct BuilderAlpha {
    pub alpha_map: AlphaMap,
}

/// The applet's own settings.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize, CosmicConfigEntry)]
#[version = 1]
pub struct GlassPrefs {
    /// Background opacity of frosted surfaces while glass is on. `None`
    /// leaves the theme's own.
    pub opacity: Option<f64>,
    /// The theme's alpha maps from before the applet first changed them, put
    /// back when opacity is handed back to the theme or glass is turned off.
    pub saved_dark: Option<AlphaMap>,
    pub saved_light: Option<AlphaMap>,
    pub open_sections: Vec<String>,
}

impl GlassPrefs {
    /// Read the settings again. The applet and Orbit Settings both write them,
    /// so a copy kept since startup can undo the other's change. Keeps the
    /// current ones if they can't be read.
    pub fn refresh(&mut self, config: &cosmic_config::Config) {
        if let Ok(saved) = Self::get_entry(config) {
            *self = saved;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_files_fill_in_defaults() {
        let glass: LiquidGlass = ron::from_str("(enabled: true, rim: 0.5)").unwrap();
        assert!(glass.enabled);
        assert_eq!(glass.rim, 0.5);
        assert_eq!(glass.bezel, LiquidGlass::default().bezel);
    }

    #[test]
    fn set_clamps_and_snaps() {
        let mut glass = LiquidGlass::default();
        Knob::Refraction.set(&mut glass, 900.0);
        assert_eq!(glass.refraction, 30.0);
        Knob::Rim.set(&mut glass, 0.3517);
        assert_eq!(glass.rim, 0.35);
        Knob::Blur.set(&mut glass, 3.6);
        assert_eq!(glass.blur, 4);
        Knob::Bezel.set(&mut glass, f64::NAN);
        assert_eq!(glass.bezel, 6.0);
    }

    #[test]
    fn defaults_sit_inside_their_ranges() {
        let defaults = LiquidGlass::default();
        for section in Section::ALL {
            for &knob in section.knobs() {
                let Some(value) = knob.get(&defaults) else {
                    continue;
                };
                let (min, max) = knob.range();
                assert!((min..=max).contains(&value), "{knob:?}");
            }
        }
    }

    #[test]
    fn labels_read_naturally() {
        assert_eq!(Knob::Bezel.display(18.0), "18 px");
        assert_eq!(Knob::StrokeWidth.display(1.4), "1.4 px");
        assert_eq!(Knob::Rim.display(0.35), "35 %");
        assert_eq!(Knob::Brightness.display(-0.1), "-10 %");
        assert_eq!(Knob::LightAngle.display(-35.0), "-35°");
        assert_eq!(Knob::Blur.display(0.0), "Clear");
        assert_eq!(Knob::Contrast.display(1.0), "1.00×");
    }

    #[test]
    fn force_opacity_snaps_into_range() {
        assert_eq!(snap_force_opacity(0.854), 0.85);
        assert_eq!(snap_force_opacity(0.0), 0.3);
        assert_eq!(snap_force_opacity(f64::NAN), FORCE_DEFAULT_OPACITY);
        let rules: LiquidGlass =
            ron::from_str(r#"(force_rules: [(app_id: "*", opacity: 0.9)])"#).unwrap();
        assert_eq!(rules.force_rules[0].app_id, ALL_WINDOWS);
    }

    #[test]
    fn builder_version_matches_libcosmic() {
        assert_eq!(BuilderAlpha::VERSION, cosmic::cosmic_theme::ThemeBuilder::VERSION);
    }

    #[test]
    fn every_knob_is_in_one_section() {
        let all: Vec<Knob> = Section::ALL.iter().flat_map(|s| s.knobs().iter().copied()).collect();
        assert_eq!(all.len(), 15);
        for (i, a) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(a), "{a:?} twice");
        }
    }
}
