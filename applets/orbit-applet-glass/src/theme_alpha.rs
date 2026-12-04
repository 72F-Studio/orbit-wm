// SPDX-License-Identifier: GPL-3.0-only

//! Background opacity of frosted surfaces.
//!
//! COSMIC ties this to blur: the theme's `alpha_map` gives each blur strength
//! an alpha, and a stronger blur gets a more see-through background. Liquid
//! glass wants the opposite (little blur, very see-through), and the compositor
//! now sets glass blur on its own, so the applet writes one alpha into every
//! slot of the map.
//!
//! The alpha is baked into the theme's colours when the theme is built from
//! its Builder, so changing it means writing the Builder's `alpha_map` and
//! rebuilding the theme, the way Settings does. A Builder that can't be read
//! in full is left alone, so a missing key never resets the user's colours to
//! defaults.

use cosmic::cosmic_theme::{AlphaMap, Theme, ThemeBuilder};
use crate::config::{APPLET_CONFIG_ID, GlassPrefs};
use cosmic_config::{Config, ConfigSet, CosmicConfigEntry};

/// A failure, with its stable code and redacted detail.
pub struct AlphaError {
    pub code: &'static str,
    pub detail: String,
}

fn err(code: &'static str, what: &str, detail: impl std::fmt::Display) -> AlphaError {
    AlphaError {
        code,
        detail: format!("{what}: {detail}"),
    }
}

/// Every slot set to the same alpha, so the blur level stops mattering.
pub fn uniform(alpha: f64) -> AlphaMap {
    let a = alpha as f32;
    AlphaMap {
        extremely_low: a,
        extremely_low_2: a,
        very_low: a,
        very_low_2: a,
        low: a,
        low_2: a,
        medium: a,
        medium_2: a,
        high: a,
        high_2: a,
        very_high: a,
        very_high_2: a,
        extremely_high: a,
        extremely_high_2: a,
    }
}

fn label(dark: bool) -> &'static str {
    if dark { "Dark theme" } else { "Light theme" }
}

fn builder_config(dark: bool) -> Result<cosmic_config::Config, AlphaError> {
    let cfg = if dark {
        ThemeBuilder::dark_config()
    } else {
        ThemeBuilder::light_config()
    };
    cfg.map_err(|e| err("ORB-G04", label(dark), e))
}

/// The Builder in full, or an error if any key is missing or unreadable.
fn read_builder(dark: bool) -> Result<ThemeBuilder, AlphaError> {
    let cfg = builder_config(dark)?;
    ThemeBuilder::get_entry(&cfg).map_err(|(errors, _)| {
        let first = errors
            .first()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown".into());
        err("ORB-G04", label(dark), first)
    })
}

/// The alpha frosted surfaces get right now, from the Dark builder.
pub fn current_alpha() -> Option<f64> {
    let builder = read_builder(true).ok()?;
    Some(builder.alpha_map.blurred_alpha(builder.frosted) as f64)
}

/// The current maps, to save before the first change.
pub fn current_maps() -> (Option<AlphaMap>, Option<AlphaMap>) {
    (
        read_builder(true).ok().map(|b| b.alpha_map),
        read_builder(false).ok().map(|b| b.alpha_map),
    )
}

/// Write `map` into one Builder and rebuild its theme. Does nothing when it
/// already matches.
fn apply_one(dark: bool, map: AlphaMap) -> Result<(), AlphaError> {
    let mut builder = read_builder(dark)?;
    if builder.alpha_map == map {
        return Ok(());
    }
    let cfg = builder_config(dark)?;
    cfg.set("alpha_map", map)
        .map_err(|e| err("ORB-G05", label(dark), e))?;
    builder.alpha_map = map;
    let theme_cfg = if dark {
        Theme::dark_config()
    } else {
        Theme::light_config()
    }
    .map_err(|e| err("ORB-G05", label(dark), e))?;
    builder
        .build()
        .write_entry(&theme_cfg)
        .map_err(|e| err("ORB-G05", label(dark), e))
}

/// Apply maps to the Dark and Light themes. `None` leaves that theme alone.
/// Both are tried; the first failure is returned.
pub fn apply(dark: Option<AlphaMap>, light: Option<AlphaMap>) -> Result<(), AlphaError> {
    let mut first = None;
    for (is_dark, map) in [(true, dark), (false, light)] {
        if let Some(map) = map
            && let Err(e) = apply_one(is_dark, map)
        {
            tracing::error!(code = e.code, detail = %e.detail, "Failed to apply theme opacity");
            first.get_or_insert(e);
        }
    }
    first.map_or(Ok(()), Err)
}

fn save(prefs: &GlassPrefs, file: Option<&Config>) -> Result<(), AlphaError> {
    file.map_or(Ok(()), |f| prefs.write_entry(f)).map_err(|e| {
        tracing::error!(?e, "Failed to save the Glass applet's settings");
        err("ORB-G06", APPLET_CONFIG_ID, e)
    })
}

/// Put the theme's opacity where the saved settings say: the pinned value
/// while glass is on, the theme's own otherwise. The applet and Orbit Settings
/// both call this and may do so at the same moment.
pub fn sync(
    prefs: &mut GlassPrefs,
    file: Option<&Config>,
    enabled: bool,
) -> Result<(), AlphaError> {
    // Maps first, then the settings: whoever changes the maps saves the
    // originals before that, so changed maps are never taken for originals.
    let (dark, light) = current_maps();
    if let Some(f) = file {
        prefs.refresh(f);
    }
    match (enabled, prefs.opacity) {
        (true, Some(alpha)) => {
            let mut saved = Ok(());
            if prefs.saved_dark.is_none() && prefs.saved_light.is_none() {
                prefs.saved_dark = dark;
                prefs.saved_light = light;
                saved = save(prefs, file);
            }
            let map = uniform(alpha);
            apply(Some(map), Some(map)).and(saved)
        }
        _ => apply(prefs.saved_dark, prefs.saved_light),
    }
}

/// Pin the opacity, or with `None` hand it back to the theme. Saved before
/// the theme changes, because the other program checks it as soon as it does.
pub fn pin(
    prefs: &mut GlassPrefs,
    file: Option<&Config>,
    enabled: bool,
    value: Option<f64>,
) -> Result<(), AlphaError> {
    if let Some(f) = file {
        prefs.refresh(f);
    }
    if prefs.opacity != value {
        prefs.opacity = value;
        save(prefs, file)?;
    }
    sync(prefs, file, enabled)?;
    if value.is_none() {
        // The theme's own maps are back; the next pin saves fresh ones.
        prefs.saved_dark = None;
        prefs.saved_light = None;
        save(prefs, file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_map_ignores_blur_level() {
        let map = uniform(0.3);
        for strength in [
            cosmic::cosmic_theme::BlurStrength::ExtremelyLow,
            cosmic::cosmic_theme::BlurStrength::Medium,
            cosmic::cosmic_theme::BlurStrength::ExtremelyHigh2,
        ] {
            assert!((map.blurred_alpha(strength) - 0.3).abs() < 1e-6);
        }
    }
}
