// SPDX-License-Identifier: GPL-3.0-only

//! What each page shows: the glass sliders and the shortcut list.

use crate::fl;
use cosmic_comp_config::LiquidGlassConfig as G;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Welcome,
    Scrolling,
    Appearance,
    Wallpaper,
    Effects,
    Corners,
    Rules,
    Shortcuts,
    Bluetooth,
    About,
}

impl Page {
    pub const ALL: [Page; 10] = [
        Page::Welcome,
        Page::Scrolling,
        Page::Appearance,
        Page::Wallpaper,
        Page::Effects,
        Page::Corners,
        Page::Rules,
        Page::Shortcuts,
        Page::Bluetooth,
        Page::About,
    ];

    pub fn title(self) -> String {
        match self {
            Page::Welcome => fl!("page-welcome"),
            Page::Scrolling => fl!("page-scrolling"),
            Page::Appearance => fl!("page-appearance"),
            Page::Wallpaper => fl!("page-wallpaper"),
            Page::Effects => fl!("page-effects"),
            Page::Corners => fl!("page-corners"),
            Page::Rules => fl!("page-rules"),
            Page::Shortcuts => fl!("page-shortcuts"),
            Page::Bluetooth => fl!("page-bluetooth"),
            Page::About => fl!("page-about"),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Page::Welcome => "starred-symbolic",
            Page::Scrolling => "view-column-symbolic",
            Page::Appearance => "weather-fog-symbolic",
            Page::Wallpaper => "preferences-desktop-wallpaper-symbolic",
            Page::Effects => "preferences-power-and-battery-symbolic",
            Page::Corners => "preferences-desktop-display-symbolic",
            Page::Rules => "view-list-symbolic",
            Page::Shortcuts => "input-keyboard-symbolic",
            Page::Bluetooth => "bluetooth-symbolic",
            Page::About => "help-about-symbolic",
        }
    }
}

/// Every setting's name and the page it's on, for search.
pub fn search_index() -> Vec<(String, Page)> {
    let entries: [(&[String], Page); 7] = [
        (
            &[
                fl!("tiling-engine"),
                fl!("hot-corner"),
                fl!("centering"),
                fl!("center-single-column"),
                fl!("dim-offscreen"),
                fl!("position-indicator"),
                fl!("bar-shape"),
                fl!("bar-track"),
                fl!("bar-height"),
                fl!("bar-width"),
                fl!("bar-offset"),
                fl!("new-window-width"),
                fl!("new-window-position"),
                fl!("swipe-glide"),
                fl!("swipe-snap"),
                fl!("swipe-overview"),
                fl!("focus-flash"),
                fl!("focus-follows-scroll"),
                fl!("focus-scroll-threshold"),
                fl!("scroll-focus-settle"),
            ],
            Page::Scrolling,
        ),
        (
            &[
                fl!("desktop-icons"),
                fl!("desktop-trash"),
                fl!("desktop-drives"),
                fl!("backdrop-blur"),
                fl!("blur-strength"),
                fl!("window-opacity"),
                fl!("liquid-glass"),
                fl!("panel-opacity"),
                fl!("section-blur-rules"),
                fl!("blur-title-bars"),
                fl!("blur-only-with-glass"),
                fl!("bezel"),
                fl!("refraction"),
                fl!("falloff"),
                fl!("chromatic"),
                fl!("rim"),
                fl!("stroke-width"),
                fl!("light-angle"),
                fl!("sheen"),
                fl!("glint"),
                fl!("glass-blur"),
                fl!("saturation"),
                fl!("brightness"),
                fl!("contrast"),
                fl!("grain"),
            ],
            Page::Appearance,
        ),
        (
            &[
                fl!("page-wallpaper"),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-video")),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-shader")),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-fps")),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-scale")),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-battery")),
                format!("{}: {}", fl!("page-wallpaper"), fl!("wallpaper-fullscreen")),
            ],
            Page::Wallpaper,
        ),
        (
            &[
                fl!("section-presets"),
                fl!("animation-speed"),
                fl!("window-animation"),
                fl!("close-animation"),
                fl!("rubber-band"),
                fl!("game-mode"),
                format!("{}: {}", fl!("section-game-mode"), fl!("game-glass")),
                format!("{}: {}", fl!("section-game-mode"), fl!("game-hot-corner")),
                format!("{}: {}", fl!("section-game-mode"), fl!("game-gestures")),
                fl!("battery-mode"),
                format!("{}: {}", fl!("section-battery"), fl!("battery-glass")),
                format!("{}: {}", fl!("section-battery"), fl!("battery-blur")),
                format!("{}: {}", fl!("section-battery"), fl!("battery-animations")),
                fl!("frame-overlay"),
            ],
            Page::Effects,
        ),
        (
            &[
                fl!("corner-dock"),
                fl!("corner-panel"),
                fl!("corner-buttons"),
                fl!("corner-popups"),
                fl!("corner-windows"),
                fl!("corner-applet-popups"),
                fl!("corner-cards"),
            ],
            Page::Corners,
        ),
        (
            &[fl!("section-width-rules"), fl!("section-opacity-rules")],
            Page::Rules,
        ),
        (&[fl!("export"), fl!("import")], Page::About),
    ];
    let mut out: Vec<(String, Page)> = entries
        .iter()
        .flat_map(|(names, page)| names.iter().map(|n| (n.clone(), *page)))
        .collect();
    out.extend(
        shortcuts()
            .into_iter()
            .flat_map(|(_, items)| items.into_iter().map(|(what, _)| (what, Page::Shortcuts))),
    );
    out
}

/// Search matches: every word of `query` appears in the name, any case.
pub fn search(query: &str) -> Vec<(String, Page)> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Vec::new();
    }
    search_index()
        .into_iter()
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            words.iter().all(|w| name.contains(w.as_str()))
        })
        .collect()
}

/// One liquid glass slider. Ranges are the compositor's own clamps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Bezel,
    Refraction,
    Rim,
    Blur,
    Falloff,
    Chromatic,
    StrokeWidth,
    LightAngle,
    Sheen,
    Glint,
    Saturation,
    Brightness,
    Contrast,
    Grain,
}

/// The Glass applet's groups, in the same order and with the same sliders.
/// Background opacity lives in the theme and stays in the applet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassGroup {
    Shape,
    Light,
    Material,
}

impl GlassGroup {
    pub const ALL: [GlassGroup; 3] = [GlassGroup::Shape, GlassGroup::Light, GlassGroup::Material];

    pub fn knobs(self) -> &'static [Knob] {
        match self {
            GlassGroup::Shape => &[
                Knob::Bezel,
                Knob::Refraction,
                Knob::Falloff,
                Knob::Chromatic,
            ],
            GlassGroup::Light => &[
                Knob::Rim,
                Knob::StrokeWidth,
                Knob::LightAngle,
                Knob::Sheen,
                Knob::Glint,
            ],
            GlassGroup::Material => &[
                Knob::Blur,
                Knob::Saturation,
                Knob::Brightness,
                Knob::Contrast,
                Knob::Grain,
            ],
        }
    }

    pub fn title(self) -> String {
        match self {
            GlassGroup::Shape => fl!("section-shape"),
            GlassGroup::Light => fl!("section-light"),
            GlassGroup::Material => fl!("section-material"),
        }
    }
}

enum Unit {
    Pixels,
    Percent,
    SignedPercent,
    Degrees,
    Times,
    Steps,
}

impl Knob {
    pub fn range(self) -> (f64, f64) {
        match self {
            Knob::Bezel => G::BEZEL_RANGE,
            Knob::Refraction => G::REFRACTION_RANGE,
            Knob::Rim => G::RIM_RANGE,
            Knob::Blur => (0.0, G::MAX_BLUR as f64),
            Knob::Falloff => G::FALLOFF_RANGE,
            Knob::Chromatic => G::CHROMATIC_RANGE,
            Knob::StrokeWidth => G::STROKE_WIDTH_RANGE,
            Knob::LightAngle => G::LIGHT_ANGLE_RANGE,
            Knob::Sheen => G::SHEEN_RANGE,
            Knob::Glint => G::GLINT_RANGE,
            Knob::Saturation => G::SATURATION_RANGE,
            Knob::Brightness => G::BRIGHTNESS_RANGE,
            Knob::Contrast => G::CONTRAST_RANGE,
            Knob::Grain => G::GRAIN_RANGE,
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

    pub fn get(self, g: &G) -> f64 {
        match self {
            Knob::Bezel => g.bezel,
            Knob::Refraction => g.refraction,
            Knob::Rim => g.rim,
            Knob::Blur => g.blur as f64,
            Knob::Falloff => g.falloff,
            Knob::Chromatic => g.chromatic,
            Knob::StrokeWidth => g.stroke_width,
            Knob::LightAngle => g.light_angle,
            Knob::Sheen => g.sheen,
            Knob::Glint => g.glint,
            Knob::Saturation => g.saturation,
            Knob::Brightness => g.brightness,
            Knob::Contrast => g.contrast,
            Knob::Grain => g.grain,
        }
    }

    /// Clamped and snapped to the step, so the file holds tidy numbers.
    pub fn set(self, g: &mut G, value: f64) {
        let (min, max) = self.range();
        let v = if value.is_finite() {
            let snapped = ((value / self.step()).round() * self.step()).clamp(min, max);
            (snapped * 1000.0).round() / 1000.0
        } else {
            min
        };
        match self {
            Knob::Bezel => g.bezel = v,
            Knob::Refraction => g.refraction = v,
            Knob::Rim => g.rim = v,
            Knob::Blur => g.blur = v as u8,
            Knob::Falloff => g.falloff = v,
            Knob::Chromatic => g.chromatic = v,
            Knob::StrokeWidth => g.stroke_width = v,
            Knob::LightAngle => g.light_angle = v,
            Knob::Sheen => g.sheen = v,
            Knob::Glint => g.glint = v,
            Knob::Saturation => g.saturation = v,
            Knob::Brightness => g.brightness = v,
            Knob::Contrast => g.contrast = v,
            Knob::Grain => g.grain = v,
        }
    }

    pub fn display(self, value: f64) -> String {
        match self.unit() {
            Unit::Pixels if self.step() < 1.0 => format!("{value:.1} px"),
            Unit::Pixels => format!("{} px", value.round() as i64),
            Unit::Percent => format!("{} %", (value * 100.0).round() as i64),
            Unit::SignedPercent => format!("{:+} %", (value * 100.0).round() as i64),
            Unit::Degrees => format!("{}°", value.round() as i64),
            Unit::Times => format!("{value:.2}×"),
            Unit::Steps if value < 0.5 => fl!("clear"),
            Unit::Steps => format!("{}", value.round() as i64),
        }
    }

    pub fn title(self) -> String {
        match self {
            Knob::Bezel => fl!("bezel"),
            Knob::Refraction => fl!("refraction"),
            Knob::Rim => fl!("rim"),
            Knob::Blur => fl!("glass-blur"),
            Knob::Falloff => fl!("falloff"),
            Knob::Chromatic => fl!("chromatic"),
            Knob::StrokeWidth => fl!("stroke-width"),
            Knob::LightAngle => fl!("light-angle"),
            Knob::Sheen => fl!("sheen"),
            Knob::Glint => fl!("glint"),
            Knob::Saturation => fl!("saturation"),
            Knob::Brightness => fl!("brightness"),
            Knob::Contrast => fl!("contrast"),
            Knob::Grain => fl!("grain"),
        }
    }

    pub fn note(self) -> String {
        match self {
            Knob::Bezel => fl!("bezel-note"),
            Knob::Refraction => fl!("refraction-note"),
            Knob::Rim => fl!("rim-note"),
            Knob::Blur => fl!("glass-blur-note"),
            Knob::Falloff => fl!("falloff-note"),
            Knob::Chromatic => fl!("chromatic-note"),
            Knob::StrokeWidth => fl!("stroke-width-note"),
            Knob::LightAngle => fl!("light-angle-note"),
            Knob::Sheen => fl!("sheen-note"),
            Knob::Glint => fl!("glint-note"),
            Knob::Saturation => fl!("saturation-note"),
            Knob::Brightness => fl!("brightness-note"),
            Knob::Contrast => fl!("contrast-note"),
            Knob::Grain => fl!("grain-note"),
        }
    }
}

/// The shortcut list, grouped. Keys match `docs/session.md`.
pub fn shortcuts() -> Vec<(String, Vec<(String, &'static str)>)> {
    vec![
        (
            fl!("section-move"),
            vec![
                (fl!("sc-focus"), "Super + ← / →"),
                (fl!("sc-scroll"), "Super + Page Up / Page Down"),
                (fl!("sc-first-last"), "Super + Home / End"),
                (fl!("sc-by-number"), "Super + Alt + 1–9"),
                (fl!("sc-overview"), "Super + Shift + O"),
            ],
        ),
        (
            fl!("section-arrange"),
            vec![
                (fl!("sc-move-window"), "Super + Shift + ← / →"),
                (fl!("sc-same-column"), "Super + Shift + ↑ / ↓"),
                (fl!("sc-move-column"), "Super + Shift + Page Up / Page Down"),
                (fl!("sc-move-ends"), "Super + Shift + Home / End"),
                (fl!("sc-center"), "Super + C"),
                (fl!("sc-squeeze"), "Super + [ / ]"),
                (fl!("sc-tabs"), "Super + S"),
                (fl!("sc-float"), "Super + G"),
                (fl!("sc-sticky"), "Super + Shift + G"),
                (fl!("sc-scratch"), "Super + `"),
                (fl!("sc-centering"), "Super + Alt + C"),
            ],
        ),
        (
            fl!("section-size"),
            vec![
                (fl!("sc-cycle-width"), "Super + R / Super + Shift + R"),
                (fl!("sc-full-width"), "Super + M"),
                (fl!("sc-equal"), "Super + E"),
                (fl!("sc-fill"), "Super + Shift + E"),
                (fl!("sc-remember"), "Super + Alt + W"),
            ],
        ),
    ]
}

/// The five moves on the welcome page.
pub fn moves() -> [(String, &'static str); 5] {
    [
        (fl!("move-focus"), "Super + ← / →"),
        (fl!("move-window"), "Super + Shift + ← / →"),
        (fl!("move-width"), "Super + R"),
        (fl!("move-overview"), "Super + Shift + O"),
        (fl!("move-tabs"), "Super + S"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_settings_across_pages() {
        crate::localize::localize();
        let hits = search("GLASS");
        assert!(hits.iter().any(|(_, p)| *p == Page::Appearance));
        assert!(hits.iter().any(|(_, p)| *p == Page::Effects));
        // No two results read the same.
        let all = search_index();
        for (name, page) in &all {
            let same = all.iter().filter(|(n, p)| n == name && p == page);
            assert_eq!(same.count(), 1, "{name}");
        }
        assert!(search("   ").is_empty());
        assert!(search("zzzz qqqq").is_empty());
    }

    #[test]
    fn every_knob_is_listed_once() {
        let all: Vec<_> = GlassGroup::ALL.iter().flat_map(|g| g.knobs()).collect();
        assert_eq!(all.len(), 14);
        for k in &all {
            assert_eq!(all.iter().filter(|x| x == &k).count(), 1);
        }
    }

    #[test]
    fn knobs_snap_into_the_compositor_range() {
        let mut g = G::default();
        for &k in GlassGroup::ALL.iter().flat_map(|g| g.knobs()) {
            let (min, max) = k.range();
            k.set(&mut g, max + 100.0);
            assert_eq!(k.get(&g), max, "{k:?}");
            k.set(&mut g, min - 100.0);
            assert_eq!(k.get(&g), min, "{k:?}");
        }
    }
}
