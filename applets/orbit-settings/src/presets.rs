// SPDX-License-Identifier: GPL-3.0-only

//! Starting points. Each preset sets a handful of settings together and
//! leaves everything else, including window rules, as it was. Every setting a
//! preset touches stays on its own page to change afterwards.

use crate::fl;
use cosmic_comp_config::{CenteringPolicy, CosmicCompConfig, WindowAnimation};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    /// Slower, softer motion, glass on, the strip centres what you focus.
    Calm,
    /// Quick motion, no glass, no glide: the least between you and the window.
    Fast,
    /// Glass while plugged in, plain blur and quicker motion on battery.
    Laptop,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Calm, Preset::Fast, Preset::Laptop];

    /// The name the command line takes.
    pub fn name(self) -> &'static str {
        match self {
            Preset::Calm => "calm",
            Preset::Fast => "fast",
            Preset::Laptop => "laptop",
        }
    }

    pub fn title(self) -> String {
        match self {
            Preset::Calm => fl!("preset-calm"),
            Preset::Fast => fl!("preset-fast"),
            Preset::Laptop => fl!("preset-laptop"),
        }
    }

    pub fn note(self) -> String {
        match self {
            Preset::Calm => fl!("preset-calm-note"),
            Preset::Fast => fl!("preset-fast-note"),
            Preset::Laptop => fl!("preset-laptop-note"),
        }
    }

    pub fn apply(self, config: &mut CosmicCompConfig) {
        let s = &mut config.scrolling;
        let e = &mut config.effects;
        match self {
            Preset::Calm => {
                s.centering = CenteringPolicy::Always;
                s.swipe_glide = true;
                s.swipe_snap = true;
                s.rubber_band = true;
                s.focus_flash = true;
                e.animation_speed = 0.8;
                e.window_animation = WindowAnimation::Pop;
                e.close_animation = WindowAnimation::Pop;
                config.liquid_glass.enabled = true;
            }
            Preset::Fast => {
                s.centering = CenteringPolicy::Lazy;
                s.swipe_glide = false;
                s.rubber_band = false;
                s.focus_flash = false;
                e.animation_speed = 1.6;
                e.window_animation = WindowAnimation::Fade;
                e.close_animation = WindowAnimation::Fade;
                config.liquid_glass.enabled = false;
            }
            Preset::Laptop => {
                e.on_battery.enabled = true;
                e.on_battery.glass = true;
                e.on_battery.backdrop_blur = true;
                e.on_battery.animations = true;
                e.fullscreen.enabled = true;
            }
        }
    }

    /// Whether the settings already match this preset.
    pub fn matches(self, config: &CosmicCompConfig) -> bool {
        let mut applied = config.clone();
        self.apply(&mut applied);
        applied == *config
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_comp_config::WidthRule;

    #[test]
    fn presets_keep_rules_and_are_recognised() {
        let mut config = CosmicCompConfig::default();
        config.scrolling.width_rules.push(WidthRule {
            app_id: "org.gnome.Nautilus".into(),
            width: 0.5,
        });
        for preset in Preset::ALL {
            let mut c = config.clone();
            preset.apply(&mut c);
            assert_eq!(c.scrolling.width_rules.len(), 1);
            assert!(preset.matches(&c), "{preset:?}");
        }
        let mut fast = config.clone();
        Preset::Fast.apply(&mut fast);
        assert!(!Preset::Calm.matches(&fast));
    }
}
