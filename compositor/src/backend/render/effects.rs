// SPDX-License-Identifier: GPL-3.0-only

//! Orbit: the `effects` key. Game mode, battery-aware effects and animation
//! speed decide here whether glass, the backdrop blur, the hot corner and the
//! strip gestures run, and how long animations take.

use std::{
    cell::Cell,
    path::Path,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use cosmic_comp_config::EffectsConfig;

static CONFIG: RwLock<Option<EffectsConfig>> = RwLock::new(None);
static ON_BATTERY: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Whether the output this thread is rendering shows a fullscreen window.
    /// KMS renders each output on its own thread, so this is per output.
    static FULLSCREEN_HERE: Cell<bool> = const { Cell::new(false) };
}

pub fn set_config(config: &EffectsConfig) {
    *CONFIG.write().unwrap() = Some(config.clamped());
}

pub fn config() -> EffectsConfig {
    CONFIG.read().unwrap().clone().unwrap_or_default()
}

/// Returns whether the power state changed.
pub fn set_on_battery(on_battery: bool) -> bool {
    ON_BATTERY.swap(on_battery, Ordering::Relaxed) != on_battery
}

pub fn on_battery() -> bool {
    ON_BATTERY.load(Ordering::Relaxed)
}

/// Called before building an output's elements.
pub fn begin_output(fullscreen: bool) {
    FULLSCREEN_HERE.with(|f| f.set(fullscreen));
}

fn battery_cut(config: &EffectsConfig) -> Option<cosmic_comp_config::BatteryEffects> {
    (config.on_battery.enabled && on_battery()).then_some(config.on_battery)
}

fn fullscreen_cut(
    config: &EffectsConfig,
    fullscreen: bool,
) -> Option<cosmic_comp_config::FullscreenEffects> {
    (config.fullscreen.enabled && fullscreen).then_some(config.fullscreen)
}

/// Whether liquid glass may run on the output being rendered. When it may
/// not, blurred surfaces get plain frost instead.
pub fn glass_allowed() -> bool {
    let config = config();
    let fullscreen = FULLSCREEN_HERE.with(Cell::get);
    !battery_cut(&config).is_some_and(|b| b.glass)
        && !fullscreen_cut(&config, fullscreen).is_some_and(|f| f.glass)
}

/// Whether the blurred desktop behind scrolling workspaces may be drawn.
pub fn backdrop_blur_allowed() -> bool {
    !battery_cut(&config()).is_some_and(|b| b.backdrop_blur)
}

/// Whether the hot corner may fire, given whether a fullscreen window has
/// focus.
pub fn hot_corner_allowed(fullscreen_focused: bool) -> bool {
    !fullscreen_cut(&config(), fullscreen_focused).is_some_and(|f| f.hot_corner)
}

/// Whether three-finger strip gestures may run, given whether a fullscreen
/// window has focus.
pub fn gestures_allowed(fullscreen_focused: bool) -> bool {
    !fullscreen_cut(&config(), fullscreen_focused).is_some_and(|f| f.gestures)
}

/// `base` scaled by the animation speed, and quicker on battery when that's
/// set.
pub fn scale_duration(base: Duration) -> Duration {
    let config = config();
    let mut speed = config.animation_speed;
    if battery_cut(&config).is_some_and(|b| b.animations) {
        speed *= EffectsConfig::BATTERY_ANIMATION_SPEEDUP;
    }
    base.div_f64(speed.max(0.1))
}

/// Whether the computer runs on battery, from `/sys/class/power_supply` (or
/// another root for tests). A connected charger or USB-C supply means no.
/// Machines without a battery are never on battery. `None` when the folder
/// can't be read.
pub fn read_on_battery(root: &Path) -> Option<bool> {
    let mut has_battery = false;
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        let kind = std::fs::read_to_string(path.join("type")).unwrap_or_default();
        match kind.trim() {
            "Battery" => {
                // Peripherals (mice, headsets) report batteries too, scoped
                // to a device. Only system batteries count.
                let scope = std::fs::read_to_string(path.join("scope")).unwrap_or_default();
                if scope.trim() != "Device" {
                    has_battery = true;
                }
            }
            "Mains" | "USB" | "USB_C" | "USB_PD" | "Wireless" => {
                let online = std::fs::read_to_string(path.join("online")).unwrap_or_default();
                if online.trim() == "1" {
                    return Some(false);
                }
            }
            _ => {}
        }
    }
    Some(has_battery)
}

/// How often the power state is checked.
pub const POWER_POLL: Duration = Duration::from_secs(5);

#[cfg(test)]
mod tests {
    use super::*;

    fn supply(root: &Path, name: &str, kind: &str, extra: &[(&str, &str)]) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("type"), format!("{kind}\n")).unwrap();
        for (file, value) in extra {
            std::fs::write(dir.join(file), format!("{value}\n")).unwrap();
        }
    }

    fn root(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("orbit-power-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn battery_is_read_from_power_supplies() {
        let laptop = root("laptop");
        supply(&laptop, "BAT0", "Battery", &[]);
        supply(&laptop, "ADP0", "Mains", &[("online", "0")]);
        assert_eq!(read_on_battery(&laptop), Some(true));
        supply(&laptop, "ucsi", "USB", &[("online", "1")]);
        assert_eq!(read_on_battery(&laptop), Some(false));

        let desktop = root("desktop");
        supply(
            &desktop,
            "hidpp_battery_0",
            "Battery",
            &[("scope", "Device")],
        );
        assert_eq!(read_on_battery(&desktop), Some(false));

        assert_eq!(read_on_battery(&desktop.join("missing")), None);
        let _ = std::fs::remove_dir_all(laptop);
        let _ = std::fs::remove_dir_all(desktop);
    }

    #[test]
    fn speed_scales_durations() {
        set_config(&EffectsConfig {
            animation_speed: 2.0,
            ..Default::default()
        });
        assert_eq!(
            scale_duration(Duration::from_millis(200)),
            Duration::from_millis(100)
        );
        set_config(&EffectsConfig::default());
        assert_eq!(
            scale_duration(Duration::from_millis(200)),
            Duration::from_millis(200)
        );
    }
}
