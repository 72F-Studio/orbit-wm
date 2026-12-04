// SPDX-License-Identifier: GPL-3.0-only

//! Orbit's compositor settings and corner radii as one tree of dotted paths,
//! for the command line (`orbit-settings get scrolling.swipe_glide`) and for
//! export and import. Every write goes through the compositor's own types, so a value of
//! the wrong kind or a misspelt name is refused before anything is saved.

use crate::{
    corner_store::{self, CornerStore},
    failure::Failure,
};
use cosmic::cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry};
use cosmic_comp_config::{
    CosmicCompConfig, EffectsConfig, LiquidGlassConfig, ScrollingConfig, TilingEngine,
};
use orbit_applet_corners::config::{CornersConfig, PILL, SLIDER_MAX, Target, is_pill};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

/// Orbit's settings, in the order they're listed. All but `corners` are the
/// compositor's keys.
pub const KEYS: [&str; 5] = [
    "tiling_engine",
    "scrolling",
    "liquid_glass",
    "effects",
    CORNERS,
];
const CORNERS: &str = "corners";
/// How a corner that follows COSMIC's Roundness, and a fully round one, are
/// written on the command line.
const AUTO: &str = "auto";
const PILL_WORD: &str = "pill";

/// A command-line, import or export problem, with its own stable code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    /// ORB-P20: no such setting.
    Unknown(String),
    /// ORB-P21: the value doesn't fit the setting.
    BadValue(String),
    /// ORB-P22: an import file couldn't be read or isn't an Orbit profile.
    BadFile(String),
    /// ORB-P23: writing an export file failed.
    WriteFile(String),
    /// ORB-P10: the compositor's settings couldn't be opened.
    Open(String),
    /// ORB-P11: saving a setting failed.
    Save(String),
    /// A problem from outside the compositor's settings, with its own code.
    Other(&'static str, String),
}

impl From<Failure> for ProfileError {
    fn from(f: Failure) -> Self {
        ProfileError::Other(f.code, f.detail)
    }
}

impl ProfileError {
    pub fn code(&self) -> &'static str {
        match self {
            ProfileError::Unknown(_) => "ORB-P20",
            ProfileError::BadValue(_) => "ORB-P21",
            ProfileError::BadFile(_) => "ORB-P22",
            ProfileError::WriteFile(_) => "ORB-P23",
            ProfileError::Open(_) => "ORB-P10",
            ProfileError::Save(_) => "ORB-P11",
            ProfileError::Other(code, _) => code,
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            ProfileError::Unknown(d)
            | ProfileError::BadValue(d)
            | ProfileError::BadFile(d)
            | ProfileError::WriteFile(d)
            | ProfileError::Open(d)
            | ProfileError::Save(d)
            | ProfileError::Other(_, d) => d,
        }
    }
}

/// An exported profile. Keys left out of a file are kept as they are on
/// import.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Profile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiling_engine: Option<TilingEngine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scrolling: Option<ScrollingConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub liquid_glass: Option<LiquidGlassConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effects: Option<EffectsConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<CornersConfig>,
}

pub fn open() -> Result<Config, ProfileError> {
    Config::new("com.system76.CosmicComp", CosmicCompConfig::VERSION)
        .map_err(|e| ProfileError::Open(format!("{e:?}")))
}

fn to_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

/// Every setting as it is now.
pub fn current(config: &Config) -> Profile {
    Profile {
        tiling_engine: Some(config.get("tiling_engine").unwrap_or_default()),
        scrolling: Some(config.get("scrolling").unwrap_or_default()),
        liquid_glass: Some(config.get("liquid_glass").unwrap_or_default()),
        effects: Some(config.get("effects").unwrap_or_default()),
        corners: Some(corner_store::saved_pins()),
    }
}

/// Orbit's defaults for every setting.
pub fn defaults() -> Profile {
    Profile {
        tiling_engine: Some(TilingEngine::default()),
        scrolling: Some(ScrollingConfig::default()),
        liquid_glass: Some(LiquidGlassConfig::default()),
        effects: Some(EffectsConfig::default()),
        corners: Some(CornersConfig::default()),
    }
}

/// Save every key the profile has. Returns the keys saved.
pub fn apply(config: &Config, profile: &Profile) -> Result<Vec<&'static str>, ProfileError> {
    fn save<T: Serialize>(
        config: &Config,
        key: &'static str,
        value: &Option<T>,
        saved: &mut Vec<&'static str>,
    ) -> Result<(), ProfileError> {
        if let Some(value) = value {
            config
                .set(key, value)
                .map_err(|e| ProfileError::Save(format!("{key}: {e:?}")))?;
            saved.push(key);
        }
        Ok(())
    }
    let mut saved = Vec::new();
    save(config, "tiling_engine", &profile.tiling_engine, &mut saved)?;
    save(config, "scrolling", &profile.scrolling, &mut saved)?;
    save(config, "liquid_glass", &profile.liquid_glass, &mut saved)?;
    save(config, "effects", &profile.effects, &mut saved)?;
    if let Some(corners) = &profile.corners {
        let mut failure = None;
        let store = CornerStore::open(&mut failure);
        let applied = store.apply(corners);
        if let Some(f) = failure.or(applied.err()) {
            return Err(f.into());
        }
        saved.push(CORNERS);
    }
    Ok(saved)
}

/// The profile as one tree, keyed by setting.
pub fn tree(profile: &Profile) -> Value {
    to_value(profile)
}

/// The value at `path` inside `tree`.
pub fn get_path<'a>(tree: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut at = tree;
    for part in path {
        at = match at {
            Value::Object(map) => map.get(*part)?,
            Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(at)
}

/// Replace the value at `path` inside `tree`. Only existing fields can be
/// set, so a typo is an error rather than a silently ignored field.
pub fn set_path(tree: &mut Value, path: &[&str], new: Value) -> Result<(), String> {
    let mut at = tree;
    for part in path {
        at = match at {
            Value::Object(map) => map.get_mut(*part),
            Value::Array(items) => part.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        }
        .ok_or_else(|| (*part).to_owned())?;
    }
    *at = new;
    Ok(())
}

/// Parse a value typed on the command line. Anything that isn't JSON is
/// taken as a bare word, so `set effects.window_animation Fade` works without
/// quotes.
pub fn parse_value(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_owned()))
}

/// A corner radius as typed: a number on the slider, `pill` or `auto`.
fn parse_corner(path: &str, name: &str, text: &str) -> Result<Value, ProfileError> {
    let target = Target::ALL
        .into_iter()
        .find(|t| t.pin_key() == name)
        .ok_or_else(|| ProfileError::Unknown(path.to_owned()))?;
    let pill = if target.allows_pill() { ", pill" } else { "" };
    match text {
        AUTO | "null" => Ok(Value::Null),
        PILL_WORD if target.allows_pill() => Ok(PILL.into()),
        _ => text
            .parse::<u32>()
            .ok()
            .filter(|v| *v <= SLIDER_MAX || (*v == PILL && target.allows_pill()))
            .map(Value::from)
            .ok_or_else(|| {
                ProfileError::BadValue(format!("{path}: expected 0 to {SLIDER_MAX}{pill} or auto"))
            }),
    }
}

fn split(path: &str) -> Result<Vec<&str>, ProfileError> {
    let parts: Vec<&str> = path.split('.').collect();
    if !KEYS.contains(&parts[0]) {
        return Err(ProfileError::Unknown(path.to_owned()));
    }
    Ok(parts)
}

pub fn get(config: &Config, path: &str) -> Result<Value, ProfileError> {
    let parts = split(path)?;
    get_path(&tree(&current(config)), &parts)
        .cloned()
        .ok_or_else(|| ProfileError::Unknown(path.to_owned()))
}

/// The profile with `path` set to `text`, checked against the real types.
pub fn with_value(profile: &Profile, path: &str, text: &str) -> Result<Profile, ProfileError> {
    let parts = split(path)?;
    let mut tree = tree(profile);
    let new = match parts.as_slice() {
        [CORNERS, name] => parse_corner(path, name, text)?,
        _ => parse_value(text),
    };
    set_path(&mut tree, &parts, new).map_err(|_| ProfileError::Unknown(path.to_owned()))?;
    from_value(tree).map_err(|e| ProfileError::BadValue(format!("{path}: {e}")))
}

/// Set one setting and save only its key.
pub fn set(config: &Config, path: &str, text: &str) -> Result<(), ProfileError> {
    let changed = with_value(&current(config), path, text)?;
    let key = split(path)?[0];
    apply(config, &only(&changed, key)).map(drop)
}

/// The part of `profile` under `key`.
pub fn only(profile: &Profile, key: &str) -> Profile {
    Profile {
        tiling_engine: profile.tiling_engine.filter(|_| key == "tiling_engine"),
        scrolling: profile.scrolling.clone().filter(|_| key == "scrolling"),
        liquid_glass: profile
            .liquid_glass
            .clone()
            .filter(|_| key == "liquid_glass"),
        effects: profile.effects.clone().filter(|_| key == "effects"),
        corners: profile.corners.clone().filter(|_| key == CORNERS),
    }
}

/// Every leaf as `(path, value)`, for `list`.
pub fn flatten(prefix: &str, value: &Value, out: &mut Vec<(String, String)>) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (k, v) in map {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&path, v, out);
            }
        }
        other => out.push((prefix.to_owned(), show(prefix, other))),
    }
}

/// The value at `path` as text, the way `set` takes it.
pub fn show(path: &str, value: &Value) -> String {
    if path.starts_with("corners.") {
        match value.as_u64() {
            None => return AUTO.into(),
            Some(v) if is_pill(v as u32) => return PILL_WORD.into(),
            Some(_) => {}
        }
    }
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Every setting as a RON file.
pub fn export(config: &Config) -> Result<String, ProfileError> {
    to_text(&current(config))
}

/// Files are written and read with implicit `Some`, so a key reads
/// `scrolling: (...)` rather than `scrolling: Some((...))`.
fn ron_options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

pub fn to_text(profile: &Profile) -> Result<String, ProfileError> {
    let pretty =
        ron::ser::PrettyConfig::default().extensions(ron::extensions::Extensions::IMPLICIT_SOME);
    ron_options()
        .to_string_pretty(profile, pretty)
        .map_err(|e| ProfileError::WriteFile(e.to_string()))
}

/// Read an exported file. Nothing is saved until `apply`.
pub fn parse(text: &str) -> Result<Profile, ProfileError> {
    let profile: Profile = ron_options()
        .from_str(text)
        .map_err(|e| ProfileError::BadFile(e.to_string()))?;
    if profile == Profile::default() {
        return Err(ProfileError::BadFile(
            "no Orbit settings in the file".into(),
        ));
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_read_and_write_through_the_real_types() {
        let profile = defaults();
        let tree = tree(&profile);
        assert_eq!(
            get_path(&tree, &["scrolling", "swipe_glide"]),
            Some(&Value::Bool(true))
        );
        let changed = with_value(&profile, "scrolling.swipe_glide", "false").unwrap();
        assert!(!changed.scrolling.as_ref().unwrap().swipe_glide);
        let changed = with_value(&changed, "scrolling.indicator_style.shape", "Square").unwrap();
        assert_eq!(
            changed.scrolling.unwrap().indicator_style.shape,
            cosmic_comp_config::IndicatorShape::Square
        );
        let changed = with_value(&profile, "effects.animation_speed", "2").unwrap();
        assert_eq!(changed.effects.unwrap().animation_speed, 2.0);
        let changed = with_value(&profile, "tiling_engine", "Scrolling").unwrap();
        assert_eq!(changed.tiling_engine, Some(TilingEngine::Scrolling));
        // Typos, unknown keys and wrong kinds are refused with their codes.
        let code = |r: Result<Profile, ProfileError>| r.unwrap_err().code();
        assert_eq!(
            code(with_value(&profile, "scrolling.swipe_glyde", "true")),
            "ORB-P20"
        );
        assert_eq!(code(with_value(&profile, "nope.x", "1")), "ORB-P20");
        assert_eq!(
            code(with_value(&profile, "scrolling.swipe_snap", "maybe")),
            "ORB-P21"
        );
    }

    #[test]
    fn corners_take_numbers_pill_and_auto() {
        let set = |path: &str, text: &str| with_value(&defaults(), path, text);
        let shown = |p: &Profile, path: &str| {
            let parts = split(path).unwrap();
            show(path, get_path(&tree(p), &parts).unwrap())
        };
        for (path, text) in [
            ("corners.dock", "14"),
            ("corners.dock", "pill"),
            ("corners.applet_popups", "0"),
            ("corners.windows", "auto"),
        ] {
            assert_eq!(shown(&set(path, text).unwrap(), path), text);
        }
        let code = |r: Result<Profile, ProfileError>| r.unwrap_err().code();
        assert_eq!(code(set("corners.windows", "pill")), "ORB-P21");
        assert_eq!(code(set("corners.dock", "33")), "ORB-P21");
        assert_eq!(code(set("corners.dock", "-1")), "ORB-P21");
        assert_eq!(code(set("corners.dok", "3")), "ORB-P20");
        // A file can hold just one corner, as a plain number.
        let one = parse("(corners: (dock: 14))").unwrap();
        assert_eq!(one.corners.unwrap().dock, Some(14));
    }

    #[test]
    fn export_round_trips_and_partial_files_keep_the_rest() {
        let text = to_text(&defaults()).unwrap();
        assert_eq!(parse(&text).unwrap(), defaults());
        assert!(!text.contains("Some("));
        let partial = parse("(effects: (frame_overlay: true))").unwrap();
        assert!(partial.scrolling.is_none());
        assert!(partial.effects.unwrap().frame_overlay);
        assert_eq!(parse("()").unwrap_err().code(), "ORB-P22");
        assert_eq!(parse("(wallpaper: 1)").unwrap_err().code(), "ORB-P22");
        assert_eq!(only(&defaults(), "effects").scrolling, None);
    }

    #[test]
    fn every_leaf_is_listed() {
        let mut out = Vec::new();
        flatten("", &tree(&defaults()), &mut out);
        for key in KEYS {
            assert!(out.iter().any(|(p, _)| p.starts_with(key)), "{key}");
        }
        assert!(
            out.iter()
                .any(|(p, v)| p == "scrolling.swipe_glide" && v == "true")
        );
    }
}
