// SPDX-License-Identifier: GPL-3.0-only

use cosmic_config::{CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

use crate::input::TouchpadOverride;

pub mod input;
#[cfg(feature = "output")]
pub mod output;
pub mod workspace;

#[derive(Debug, Deserialize, Serialize, Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EdidProduct {
    pub manufacturer: [char; 3],
    pub product: u16,
    pub serial: Option<u32>,
    pub manufacture_week: i32,
    pub manufacture_year: i32,
    pub model_year: Option<i32>,
}

#[cfg(feature = "libdisplay-info")]
impl From<libdisplay_info::edid::VendorProduct> for EdidProduct {
    fn from(vp: libdisplay_info::edid::VendorProduct) -> Self {
        Self {
            manufacturer: vp.manufacturer,
            product: vp.product,
            serial: vp.serial,
            manufacture_week: vp.manufacture_week,
            manufacture_year: vp.manufacture_year,
            model_year: vp.model_year,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeyboardConfig {
    /// Boot state for numlock
    pub numlock_state: NumlockState,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumlockState {
    BootOn,
    #[default]
    BootOff,
    LastBoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AppearanceConfig {
    pub clip_floating_windows: bool,
    pub clip_tiled_windows: bool,
    pub shadow_tiled_windows: bool,
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        AppearanceConfig {
            clip_floating_windows: true,
            clip_tiled_windows: true,
            shadow_tiled_windows: false,
        }
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecorationPreference {
    ClientSide,
    #[default]
    ServerSide,
}

/// Selects the layout engine used when a workspace has tiling enabled.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum TilingEngine {
    /// COSMIC's tree-based tiling layout.
    #[default]
    Classic,
    /// A horizontally scrolling strip of tiled columns.
    Scrolling,
}

impl TilingEngine {
    pub fn effective_workspace_layout(
        self,
        configured: workspace::WorkspaceLayout,
    ) -> workspace::WorkspaceLayout {
        match self {
            Self::Classic => configured,
            Self::Scrolling => workspace::WorkspaceLayout::Vertical,
        }
    }
}

/// Orbit: how the strip scrolls when focus moves to another column.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum CenteringPolicy {
    /// Scroll only as far as needed to show the focused column.
    #[default]
    Lazy,
    /// Always centre the focused column.
    Always,
    /// Centre the focused column only when it isn't already fully visible.
    OnOverflow,
}

/// Orbit: a screen corner that opens the strip overview.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum HotCorner {
    #[default]
    Off,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Orbit: the ends of the strip position bar.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum IndicatorShape {
    /// Fully rounded ends.
    #[default]
    Pill,
    /// Square ends.
    Square,
}

/// Orbit: how the strip position bar looks.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct IndicatorStyle {
    pub shape: IndicatorShape,
    /// Draw the dim track the thumb slides along. Off leaves only the thumb.
    pub track: bool,
    /// Thickness in logical pixels.
    pub height: u8,
    /// Length of the track as a fraction of the screen's usable width,
    /// centred.
    pub width: f64,
    /// Gap between the bar and the bottom of the usable area, in logical
    /// pixels.
    pub offset: u8,
}

impl IndicatorStyle {
    pub const HEIGHT_RANGE: (u8, u8) = (2, 12);
    pub const WIDTH_RANGE: (f64, f64) = (0.1, 1.0);
    pub const OFFSET_RANGE: (u8, u8) = (0, 48);

    /// Every value made safe to use even if the stored one is bad.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        Self {
            shape: self.shape,
            track: self.track,
            height: self
                .height
                .clamp(Self::HEIGHT_RANGE.0, Self::HEIGHT_RANGE.1),
            width: if self.width.is_finite() {
                self.width.clamp(Self::WIDTH_RANGE.0, Self::WIDTH_RANGE.1)
            } else {
                d.width
            },
            offset: self
                .offset
                .clamp(Self::OFFSET_RANGE.0, Self::OFFSET_RANGE.1),
        }
    }
}

impl Default for IndicatorStyle {
    fn default() -> Self {
        // The look the bar had before it could be styled.
        Self {
            shape: IndicatorShape::Pill,
            track: true,
            height: 4,
            width: 1.0,
            offset: 8,
        }
    }
}

/// Orbit: where a newly opened window's column goes in the strip.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum NewWindowPosition {
    /// Right after the focused column.
    #[default]
    AfterFocused,
    /// At the end of the strip.
    End,
}

/// Orbit: open windows of one app at a set column width.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct WidthRule {
    /// Matches the window's app ID exactly, ignoring case (for example
    /// `org.kde.kate` or `firefox`).
    pub app_id: String,
    /// Column width as a fraction of the output width.
    pub width: f64,
}

/// Orbit: give windows of one app their own opacity on Scrolling workspaces.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct OpacityRule {
    /// Matches the window's app ID exactly, ignoring case (for example
    /// `Claude` or `mpv`).
    pub app_id: String,
    /// Opacity for that app's windows, used instead of `window_opacity`.
    pub opacity: f64,
}

/// Orbit: what the strip does once a pan has moved focus to another window
/// and the fingers are lifted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub enum ScrollFocusSettle {
    /// Leave the strip where the pan left it.
    #[default]
    Stay,
    /// Scroll just enough to show the newly focused window in full.
    Reveal,
    /// Centre the newly focused window.
    Center,
}

/// Orbit: settings for the Scrolling tiling engine.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ScrollingConfig {
    /// Width of a newly opened window's column, as a fraction of the output
    /// width. Clamped to `MIN_COLUMN_WIDTH..=1.0` when used.
    pub new_column_width: f64,
    /// Focus the window that a touchpad pan scrolls into, once enough of it is
    /// on screen. Off keeps focus where it was while panning.
    pub focus_follows_scroll: bool,
    /// How much of a window's width must be on screen before a pan focuses
    /// it, as a fraction. Clamped to `0.1..=1.0` when used.
    pub focus_scroll_threshold: f64,
    /// What the strip does after a pan has moved focus, once the fingers are
    /// lifted.
    pub scroll_focus_settle: ScrollFocusSettle,
    /// After a three-finger swipe, keep the strip moving with the speed the
    /// fingers had, slowing to a stop.
    pub swipe_glide: bool,
    /// Where a glide stops, line the nearest column up with the screen edge
    /// (or centre it, when centering is Always).
    pub swipe_snap: bool,
    /// Push the pointer into this corner to open the strip overview.
    pub hot_corner: HotCorner,
    /// Pulse the focused window's outline after a jump (by number, from the
    /// overview, to the first or last column).
    pub focus_flash: bool,
    /// Three fingers up open the strip overview; down close it.
    pub swipe_overview: bool,
    /// Panning past either end of the strip stretches a little and springs
    /// back when the fingers lift.
    pub rubber_band: bool,
    /// Blur the wallpaper and desktop icons behind scrolling workspaces.
    pub backdrop_blur: bool,
    /// How strongly the backdrop is blurred, from `MIN_BLUR_STRENGTH` (soft,
    /// shapes still readable) to `MAX_BLUR_STRENGTH` (a smooth wash).
    pub backdrop_blur_strength: u8,
    /// Opacity of tiled windows fully on screen on a Scrolling workspace,
    /// the focused one included. Below 1.0 the blurred backdrop shows
    /// through. Partly off-screen windows ignore it and use
    /// `offscreen_opacity` alone.
    pub window_opacity: f64,
    /// How the strip scrolls when focus moves.
    pub centering: CenteringPolicy,
    /// Centre the column when a workspace has only one.
    pub center_single_column: bool,
    /// Where new windows open.
    pub new_window_position: NewWindowPosition,
    /// Opacity of windows that are partly off screen. 1.0 turns dimming off.
    pub offscreen_opacity: f64,
    /// Show a thin bar at the bottom of the screen marking which part of the
    /// strip is visible, when the strip is wider than the screen.
    pub position_indicator: bool,
    /// Shape, size and placement of the position bar.
    pub indicator_style: IndicatorStyle,
    /// Per-app widths for new windows, checked before `new_column_width`.
    pub width_rules: Vec<WidthRule>,
    /// Per-app opacity, checked before `window_opacity`.
    pub opacity_rules: Vec<OpacityRule>,
}

impl ScrollingConfig {
    /// Narrowest column a new window may open with.
    pub const MIN_COLUMN_WIDTH: f64 = 0.25;
    /// Width presets offered for new windows.
    pub const NEW_COLUMN_WIDTH_PRESETS: [f64; 4] = [0.25, 0.5, 0.75, 0.9];
    /// Softest backdrop blur.
    pub const MIN_BLUR_STRENGTH: u8 = 1;
    /// Strongest backdrop blur the blur shader supports.
    pub const MAX_BLUR_STRENGTH: u8 = 14;
    /// Lowest window opacity allowed. Below this text gets hard to read even
    /// over a heavy blur.
    pub const MIN_WINDOW_OPACITY: f64 = 0.3;

    /// `backdrop_blur_strength`, made safe to use even if the stored value is bad.
    pub fn clamped_backdrop_blur_strength(&self) -> u8 {
        self.backdrop_blur_strength
            .clamp(Self::MIN_BLUR_STRENGTH, Self::MAX_BLUR_STRENGTH)
    }

    /// `window_opacity`, made safe to use even if the stored value is bad.
    pub fn clamped_window_opacity(&self) -> f64 {
        if self.window_opacity.is_finite() {
            self.window_opacity.clamp(Self::MIN_WINDOW_OPACITY, 1.0)
        } else {
            1.0
        }
    }

    /// `new_column_width`, made safe to use even if the stored value is bad.
    pub fn clamped_new_column_width(&self) -> f64 {
        if self.new_column_width.is_finite() {
            self.new_column_width.clamp(Self::MIN_COLUMN_WIDTH, 1.0)
        } else {
            Self::default().new_column_width
        }
    }

    /// `offscreen_opacity`, made safe to use even if the stored value is bad.
    pub fn clamped_offscreen_opacity(&self) -> f64 {
        if self.offscreen_opacity.is_finite() {
            self.offscreen_opacity.clamp(0.2, 1.0)
        } else {
            1.0
        }
    }

    /// The opacity on-screen windows of `app_id` should have: the first
    /// matching opacity rule, otherwise `window_opacity`. Always clamped.
    pub fn window_opacity_for(&self, app_id: &str) -> f64 {
        self.opacity_rules
            .iter()
            .find(|rule| !rule.app_id.is_empty() && rule.app_id.eq_ignore_ascii_case(app_id))
            .filter(|rule| rule.opacity.is_finite())
            .map(|rule| rule.opacity.clamp(Self::MIN_WINDOW_OPACITY, 1.0))
            .unwrap_or_else(|| self.clamped_window_opacity())
    }

    /// The width a new window of `app_id` should open with.
    pub fn new_column_width_for(&self, app_id: &str) -> f64 {
        self.width_rules
            .iter()
            .find(|rule| !rule.app_id.is_empty() && rule.app_id.eq_ignore_ascii_case(app_id))
            .filter(|rule| rule.width.is_finite())
            .map(|rule| rule.width.clamp(Self::MIN_COLUMN_WIDTH, 1.0))
            .unwrap_or_else(|| self.clamped_new_column_width())
    }

    /// `focus_scroll_threshold`, made safe to use even if the stored value is bad.
    pub fn clamped_focus_scroll_threshold(&self) -> f64 {
        if self.focus_scroll_threshold.is_finite() {
            self.focus_scroll_threshold.clamp(0.1, 1.0)
        } else {
            Self::default().focus_scroll_threshold
        }
    }
}

impl Default for ScrollingConfig {
    fn default() -> Self {
        Self {
            new_column_width: 0.5,
            focus_follows_scroll: false,
            focus_scroll_threshold: 0.6,
            scroll_focus_settle: ScrollFocusSettle::Stay,
            swipe_glide: true,
            swipe_snap: true,
            hot_corner: HotCorner::Off,
            focus_flash: true,
            swipe_overview: true,
            rubber_band: true,
            backdrop_blur: true,
            backdrop_blur_strength: 12,
            window_opacity: 1.0,
            centering: CenteringPolicy::Lazy,
            center_single_column: false,
            new_window_position: NewWindowPosition::AfterFocused,
            offscreen_opacity: 1.0,
            position_indicator: true,
            indicator_style: IndicatorStyle::default(),
            width_rules: Vec::new(),
            opacity_rules: Vec::new(),
        }
    }
}

/// Orbit: draw blurred panels, menus and apps as liquid glass. The backdrop
/// bends near their edges, the colours split a little where it bends, and a
/// lit stroke runs along the rim. The full-screen Scrolling backdrop stays
/// flat.
///
/// Every range below was checked by eye with the other values at their ends
/// too. Wider ones smear lines from outside the surface, fringe in rainbows or
/// turn the stroke into a painted frame.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct LiquidGlassConfig {
    pub enabled: bool,
    /// Width of the bending band along the edge, in logical pixels.
    pub bezel: f64,
    /// How far the backdrop is pulled at the very edge, in logical pixels.
    pub refraction: f64,
    /// How far red and blue split from green where the glass bends.
    pub chromatic: f64,
    /// Blur behind glass surfaces, on the same 1 to 14 scale as the Scrolling
    /// backdrop. 0 is clear glass. Replaces the theme's frosted strength for
    /// those surfaces while glass is on.
    pub blur: u8,
    /// Shapes the bend: below 1 spreads it wider and softer, above 1 keeps it
    /// tight to the edge.
    pub falloff: f64,
    /// Colour boost of what shows through. 1 leaves it as is.
    pub saturation: f64,
    /// Lightens (above 0) or darkens (below 0) what shows through.
    pub brightness: f64,
    /// Contrast of what shows through. 1 leaves it as is.
    pub contrast: f64,
    /// Fine noise over the glass, which hides banding in soft gradients.
    pub grain: f64,
    /// Brightness of the lit stroke. 0 turns it off.
    pub rim: f64,
    /// Width of the stroke, in logical pixels.
    pub stroke_width: f64,
    /// Where the light comes from, in degrees from straight up. Negative is
    /// from the left.
    pub light_angle: f64,
    /// Soft glow just inside the lit edge.
    pub sheen: f64,
    /// Highlight on the edge facing away from the light.
    pub glint: f64,
    /// Windows that get glass behind them whether or not they ask for blur,
    /// drawn at the rule's opacity so the glass shows through. Works with
    /// glass off too, as plain frosted blur.
    pub force_rules: Vec<ForceGlassRule>,
    /// Forced glass covers the title bar COSMIC draws for a window too, as
    /// one pane with the window.
    pub force_title_bars: bool,
    /// Force rules apply only while glass is on. Off, they give plain frosted
    /// blur when glass is off.
    pub force_only_with_glass: bool,
}

/// Orbit: glass behind every window of one app.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ForceGlassRule {
    /// The app's ID, matched without regard to case. `*` matches every window
    /// that has no rule of its own.
    pub app_id: String,
    /// Opacity of the app's windows. Clamped to
    /// `LiquidGlassConfig::FORCE_OPACITY_RANGE` when used.
    pub opacity: f64,
}

impl Default for ForceGlassRule {
    fn default() -> Self {
        Self {
            app_id: String::new(),
            opacity: 0.85,
        }
    }
}

impl LiquidGlassConfig {
    pub const BEZEL_RANGE: (f64, f64) = (6.0, 36.0);
    pub const REFRACTION_RANGE: (f64, f64) = (0.0, 30.0);
    pub const CHROMATIC_RANGE: (f64, f64) = (0.0, 0.08);
    pub const MAX_BLUR: u8 = 8;
    pub const FALLOFF_RANGE: (f64, f64) = (0.5, 2.0);
    pub const SATURATION_RANGE: (f64, f64) = (1.0, 1.5);
    pub const BRIGHTNESS_RANGE: (f64, f64) = (-0.2, 0.2);
    pub const CONTRAST_RANGE: (f64, f64) = (0.8, 1.3);
    pub const GRAIN_RANGE: (f64, f64) = (0.0, 0.06);
    pub const RIM_RANGE: (f64, f64) = (0.0, 1.0);
    pub const STROKE_WIDTH_RANGE: (f64, f64) = (0.6, 2.5);
    pub const LIGHT_ANGLE_RANGE: (f64, f64) = (-60.0, 60.0);
    pub const SHEEN_RANGE: (f64, f64) = (0.0, 1.0);
    pub const GLINT_RANGE: (f64, f64) = (0.0, 0.7);
    /// Below this, text in a forced window gets hard to read.
    pub const FORCE_OPACITY_RANGE: (f64, f64) = (0.3, 1.0);
    /// The app ID that matches every window without a rule of its own.
    pub const ALL_WINDOWS: &'static str = "*";

    /// Every value made safe to use even if the stored one is bad.
    pub fn clamped(&self) -> Self {
        let d = Self::default();
        let fix = |value: f64, fallback: f64, (min, max): (f64, f64)| {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        };
        Self {
            enabled: self.enabled,
            bezel: fix(self.bezel, d.bezel, Self::BEZEL_RANGE),
            refraction: fix(self.refraction, d.refraction, Self::REFRACTION_RANGE),
            chromatic: fix(self.chromatic, d.chromatic, Self::CHROMATIC_RANGE),
            blur: self.blur.min(Self::MAX_BLUR),
            falloff: fix(self.falloff, d.falloff, Self::FALLOFF_RANGE),
            saturation: fix(self.saturation, d.saturation, Self::SATURATION_RANGE),
            brightness: fix(self.brightness, d.brightness, Self::BRIGHTNESS_RANGE),
            contrast: fix(self.contrast, d.contrast, Self::CONTRAST_RANGE),
            grain: fix(self.grain, d.grain, Self::GRAIN_RANGE),
            rim: fix(self.rim, d.rim, Self::RIM_RANGE),
            stroke_width: fix(self.stroke_width, d.stroke_width, Self::STROKE_WIDTH_RANGE),
            light_angle: fix(self.light_angle, d.light_angle, Self::LIGHT_ANGLE_RANGE),
            sheen: fix(self.sheen, d.sheen, Self::SHEEN_RANGE),
            glint: fix(self.glint, d.glint, Self::GLINT_RANGE),
            force_rules: self
                .force_rules
                .iter()
                .filter(|rule| !rule.app_id.trim().is_empty())
                .map(|rule| ForceGlassRule {
                    app_id: rule.app_id.trim().to_string(),
                    opacity: fix(rule.opacity, 0.85, Self::FORCE_OPACITY_RANGE),
                })
                .collect(),
            force_title_bars: self.force_title_bars,
            force_only_with_glass: self.force_only_with_glass,
        }
    }

    /// Opacity for a window of `app_id` if a force rule covers it. An app's
    /// own rule wins over `*`.
    pub fn force_opacity(&self, app_id: &str) -> Option<f64> {
        let rules = &self.force_rules;
        rules
            .iter()
            .find(|rule| {
                rule.app_id != Self::ALL_WINDOWS && rule.app_id.eq_ignore_ascii_case(app_id)
            })
            .or_else(|| rules.iter().find(|rule| rule.app_id == Self::ALL_WINDOWS))
            .map(|rule| rule.opacity)
    }
}

impl Default for LiquidGlassConfig {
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

/// Orbit: what turns off while a window is fullscreen on an output, so games
/// and video get the GPU and aren't interrupted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct FullscreenEffects {
    pub enabled: bool,
    /// Liquid glass falls back to plain blur on that output.
    pub glass: bool,
    /// The hot corner does nothing while the fullscreen window has focus.
    pub hot_corner: bool,
    /// Three-finger strip swipes and swipe-up overview are ignored.
    pub gestures: bool,
}

impl Default for FullscreenEffects {
    fn default() -> Self {
        Self {
            enabled: true,
            glass: true,
            hot_corner: true,
            gestures: false,
        }
    }
}

/// Orbit: what turns down while the computer runs on battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct BatteryEffects {
    pub enabled: bool,
    /// Liquid glass falls back to plain blur.
    pub glass: bool,
    /// The blurred desktop behind scrolling workspaces is turned off.
    pub backdrop_blur: bool,
    /// Strip animations run quicker.
    pub animations: bool,
}

impl Default for BatteryEffects {
    fn default() -> Self {
        Self {
            enabled: true,
            glass: true,
            backdrop_blur: false,
            animations: false,
        }
    }
}

/// Orbit: how windows appear, or disappear.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum WindowAnimation {
    Off,
    Fade,
    /// Fade with a slight grow on open or shrink on close.
    #[default]
    Pop,
}

/// Orbit: effects, motion and performance. A key of its own (`effects`).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct EffectsConfig {
    /// Speed of strip and window animations. 2.0 is twice as fast.
    pub animation_speed: f64,
    /// How a window appears when it opens.
    pub window_animation: WindowAnimation,
    /// How a window disappears when it closes.
    pub close_animation: WindowAnimation,
    pub fullscreen: FullscreenEffects,
    pub on_battery: BatteryEffects,
    /// Draw frame times in a corner of every output.
    pub frame_overlay: bool,
}

impl Default for EffectsConfig {
    fn default() -> Self {
        Self {
            animation_speed: 1.0,
            window_animation: WindowAnimation::Pop,
            close_animation: WindowAnimation::Pop,
            fullscreen: FullscreenEffects::default(),
            on_battery: BatteryEffects::default(),
            frame_overlay: false,
        }
    }
}

impl EffectsConfig {
    pub const ANIMATION_SPEED_RANGE: (f64, f64) = (0.5, 2.0);
    /// How much quicker animations get on battery when that's on.
    pub const BATTERY_ANIMATION_SPEEDUP: f64 = 1.6;

    pub fn clamped(&self) -> Self {
        let (min, max) = Self::ANIMATION_SPEED_RANGE;
        Self {
            animation_speed: if self.animation_speed.is_finite() {
                self.animation_speed.clamp(min, max)
            } else {
                1.0
            },
            ..self.clone()
        }
    }
}

#[derive(Clone, Debug, PartialEq, CosmicConfigEntry)]
#[version = 1]
pub struct CosmicCompConfig {
    pub workspaces: workspace::WorkspaceConfig,
    pub pinned_workspaces: Vec<workspace::PinnedWorkspace>,
    pub input_default: input::InputConfig,
    pub input_touchpad: input::InputConfig,
    pub input_touchpad_override: TouchpadOverride,
    pub input_devices: HashMap<String, input::InputConfig>,
    pub xkb_config: XkbConfig,
    pub keyboard_config: KeyboardConfig,
    /// Autotiling enabled
    pub autotile: bool,
    /// Selects the tiling layout engine independently of whether tiling is enabled
    pub tiling_engine: TilingEngine,
    /// Orbit: Scrolling engine settings
    pub scrolling: ScrollingConfig,
    /// Orbit: liquid glass on blurred surfaces. A key of its own, so tools
    /// that rewrite `scrolling` can't switch it off.
    pub liquid_glass: LiquidGlassConfig,
    /// Orbit: game mode, battery, motion and the frame overlay.
    pub effects: EffectsConfig,
    /// Determines the behavior of the autotile variable
    /// If set to Global, autotile applies to all windows in all workspaces
    /// If set to PerWorkspace, autotile only applies to new windows, and new workspaces
    pub autotile_behavior: TileBehavior,
    /// Active hint enabled
    pub active_hint: bool,
    /// Enables changing keyboard focus to windows when the cursor passes into them
    pub focus_follows_cursor: bool,
    /// Enables warping the cursor to the focused window when focus changes due to keyboard input
    pub cursor_follows_focus: bool,
    /// The delay in milliseconds before focus follows mouse (if enabled)
    pub focus_follows_cursor_delay: u64,
    /// Let X11 applications scale themselves
    pub descale_xwayland: XwaylandDescaling,
    /// Let X11 applications snoop on certain key-presses to allow for global shortcuts
    pub xwayland_eavesdropping: XwaylandEavesdropping,
    /// The threshold before windows snap themselves to output edges
    pub edge_snap_threshold: u32,
    pub accessibility_zoom: ZoomConfig,
    pub appearance_settings: AppearanceConfig,
    /// When the cursor hides itself: idle, fullscreen idle, typing, touch
    pub cursor_hide: CursorHideConfig,
    /// Briefly magnify the cursor when the pointer is shaken, to help locate it
    pub cursor_shake_to_find: bool,
    /// Cursor size in logical pixels. `None` falls back to `$XCURSOR_SIZE`
    pub cursor_size: Option<u32>,
    pub activation_policy: ActivationPolicy,
    pub decoration_preference: DecorationPreference,
}

impl Default for CosmicCompConfig {
    fn default() -> Self {
        Self {
            workspaces: Default::default(),
            pinned_workspaces: Vec::new(),
            input_default: Default::default(),
            // By default, enable tap-to-click and disable-while-typing.
            input_touchpad: input::InputConfig {
                state: input::DeviceState::Enabled,
                click_method: Some(input::ClickMethod::Clickfinger),
                disable_while_typing: Some(true),
                tap_config: Some(input::TapConfig {
                    enabled: true,
                    button_map: Some(input::TapButtonMap::LeftRightMiddle),
                    drag: true,
                    drag_lock: false,
                }),
                ..Default::default()
            },
            input_touchpad_override: Default::default(),
            input_devices: Default::default(),
            xkb_config: Default::default(),
            keyboard_config: Default::default(),
            autotile: Default::default(),
            tiling_engine: Default::default(),
            scrolling: Default::default(),
            liquid_glass: Default::default(),
            effects: Default::default(),
            autotile_behavior: Default::default(),
            active_hint: true,
            focus_follows_cursor: false,
            cursor_follows_focus: false,
            focus_follows_cursor_delay: 250,
            descale_xwayland: XwaylandDescaling::Fractional,
            xwayland_eavesdropping: XwaylandEavesdropping::default(),
            edge_snap_threshold: 0,
            accessibility_zoom: ZoomConfig::default(),
            appearance_settings: AppearanceConfig::default(),
            cursor_hide: CursorHideConfig::default(),
            cursor_shake_to_find: true,
            cursor_size: None,
            activation_policy: ActivationPolicy::default(),
            decoration_preference: DecorationPreference::default(),
        }
    }
}

#[derive(Debug, Default, Copy, Clone, PartialEq, Deserialize, Serialize)]
pub enum TileBehavior {
    #[default]
    Global,
    PerWorkspace,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct XkbConfig {
    pub rules: String,
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: Option<String>,
    #[serde(default = "default_repeat_delay")]
    pub repeat_delay: u32,
    #[serde(default = "default_repeat_rate")]
    pub repeat_rate: u32,
}

impl Default for XkbConfig {
    fn default() -> XkbConfig {
        XkbConfig {
            rules: String::new(),
            model: String::new(),
            layout: String::new(),
            variant: String::new(),
            options: None,
            repeat_delay: default_repeat_delay(),
            repeat_rate: default_repeat_rate(),
        }
    }
}

fn default_repeat_rate() -> u32 {
    25
}

fn default_repeat_delay() -> u32 {
    600
}

/// What the cursor idle timer should do when it fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideDecision {
    /// Nothing applies in this context; drop the timer until the next activity.
    Drop,
    /// Hide the cursor now.
    Hide,
    /// Not yet — re-arm for this long.
    RearmAfter(Duration),
}

/// When the cursor hides itself. Every trigger is revealed by pointer input, so
/// these differ only in what arms the hide and after how long.
// `default`: a trigger added later must not make every existing file fail to
// deserialize, which `get_entry` would swallow as "reset everyone to defaults".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct CursorHideConfig {
    /// Seconds of pointer inactivity before hiding, anywhere. `None` disables.
    pub idle_timeout: Option<u32>,
    /// Seconds of pointer inactivity before hiding over a fullscreen window.
    /// Shortens `idle_timeout` in fullscreen; it never lengthens it.
    pub fullscreen_idle_timeout: Option<u32>,
    /// Hide as soon as a key is pressed.
    pub while_typing: bool,
    /// Hide on touch input, until the pointer next moves.
    pub after_touch: bool,
}

impl CursorHideConfig {
    /// The shortest timeout that applies right now, if any.
    pub fn effective_timeout(&self, fullscreen: bool) -> Option<Duration> {
        let secs = if fullscreen {
            match (self.idle_timeout, self.fullscreen_idle_timeout) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        } else {
            self.idle_timeout
        }?;
        Some(Duration::from_secs(secs as u64))
    }

    /// What to do when the idle timer fires after `elapsed` without pointer input.
    pub fn resolve(&self, elapsed: Duration, fullscreen: bool) -> HideDecision {
        match self.effective_timeout(fullscreen) {
            None => HideDecision::Drop,
            Some(timeout) if elapsed >= timeout => HideDecision::Hide,
            Some(timeout) => HideDecision::RearmAfter(timeout - elapsed),
        }
    }

    /// How long to wait before the idle timer should next fire, given how long
    /// it has been since the last pointer event. Pessimistic: fullscreen only
    /// ever shortens a timeout, so arming as if fullscreen cannot fire too
    /// late, and `resolve` corrects an early fire once the context is known.
    pub fn arm_delay(&self, since_pointer_activity: Duration) -> Option<Duration> {
        Some(
            self.effective_timeout(true)?
                .saturating_sub(since_pointer_activity),
        )
    }
}

impl Default for CursorHideConfig {
    fn default() -> Self {
        CursorHideConfig {
            idle_timeout: None,
            fullscreen_idle_timeout: Some(3),
            while_typing: false,
            after_touch: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct ZoomConfig {
    pub start_on_login: bool,
    pub show_overlay: bool,
    pub increment: u32,
    pub view_moves: ZoomMovement,
    pub enable_mouse_zoom_shortcuts: bool,
}

impl ZoomConfig {
    pub const ZOOM_INCREMENT_PRESETS: &[u32] = &[10, 25, 50, 75, 100, 150, 200];
}

impl Default for ZoomConfig {
    fn default() -> Self {
        ZoomConfig {
            start_on_login: false,
            show_overlay: true,
            increment: 50,
            view_moves: ZoomMovement::Continuously,
            enable_mouse_zoom_shortcuts: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum ZoomMovement {
    OnEdge,
    Centered,
    Continuously,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct XwaylandEavesdropping {
    pub keyboard: EavesdroppingKeyboardMode,
    pub pointer: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum EavesdroppingKeyboardMode {
    #[default]
    None,
    Modifiers,
    Combinations,
    All,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
pub enum ActivationPolicy {
    #[default]
    Focus,
    FocusIfActiveWorkspace,
    Urgent,
}

#[derive(Debug, Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum XwaylandDescaling {
    #[serde(rename = "true")]
    Enabled,
    #[serde(rename = "false")]
    Disabled,
    #[default]
    Fractional,
}

#[cfg(test)]
mod test {
    use super::{CursorHideConfig, HideDecision};
    use std::time::Duration;

    const OFF: CursorHideConfig = CursorHideConfig {
        idle_timeout: None,
        fullscreen_idle_timeout: None,
        while_typing: false,
        after_touch: false,
    };

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn no_timeout_never_hides() {
        assert_eq!(OFF.resolve(secs(600), false), HideDecision::Drop);
        assert_eq!(OFF.resolve(secs(600), true), HideDecision::Drop);
    }

    #[test]
    fn global_timeout_applies_everywhere() {
        let cfg = CursorHideConfig {
            idle_timeout: Some(10),
            ..OFF
        };
        assert_eq!(
            cfg.resolve(secs(4), false),
            HideDecision::RearmAfter(secs(6))
        );
        assert_eq!(cfg.resolve(secs(10), false), HideDecision::Hide);
        // A fullscreen window must not suppress an enabled global timeout.
        assert_eq!(cfg.resolve(secs(10), true), HideDecision::Hide);
    }

    #[test]
    fn fullscreen_timeout_only_applies_in_fullscreen() {
        let cfg = CursorHideConfig {
            fullscreen_idle_timeout: Some(3),
            ..OFF
        };
        assert_eq!(cfg.resolve(secs(3), true), HideDecision::Hide);
        assert_eq!(cfg.resolve(secs(600), false), HideDecision::Drop);
    }

    #[test]
    fn fullscreen_shortens_but_never_lengthens() {
        let short_fs = CursorHideConfig {
            idle_timeout: Some(10),
            fullscreen_idle_timeout: Some(3),
            ..OFF
        };
        assert_eq!(short_fs.resolve(secs(3), true), HideDecision::Hide);
        assert_eq!(
            short_fs.resolve(secs(3), false),
            HideDecision::RearmAfter(secs(7))
        );

        let long_fs = CursorHideConfig {
            idle_timeout: Some(3),
            fullscreen_idle_timeout: Some(30),
            ..OFF
        };
        assert_eq!(long_fs.resolve(secs(3), true), HideDecision::Hide);
    }

    #[test]
    fn boundary_is_inclusive() {
        let cfg = CursorHideConfig {
            idle_timeout: Some(5),
            ..OFF
        };
        assert_eq!(
            cfg.resolve(Duration::from_millis(4999), false),
            HideDecision::RearmAfter(Duration::from_millis(1))
        );
        assert_eq!(cfg.resolve(secs(5), false), HideDecision::Hide);
        assert_eq!(cfg.resolve(secs(6), false), HideDecision::Hide);
    }

    #[test]
    fn arm_delay_measures_from_the_last_pointer_event() {
        let cfg = CursorHideConfig {
            idle_timeout: Some(10),
            ..OFF
        };
        assert_eq!(cfg.arm_delay(Duration::ZERO), Some(secs(10)));
        assert_eq!(cfg.arm_delay(secs(4)), Some(secs(6)));
        // Exactly due, and past due: fire immediately rather than deferring.
        assert_eq!(cfg.arm_delay(secs(10)), Some(Duration::ZERO));
        assert_eq!(cfg.arm_delay(secs(600)), Some(Duration::ZERO));

        // Armed against the shortest timeout that any context could want.
        let fs = CursorHideConfig {
            idle_timeout: Some(10),
            fullscreen_idle_timeout: Some(3),
            ..OFF
        };
        assert_eq!(fs.arm_delay(secs(1)), Some(secs(2)));

        assert_eq!(OFF.arm_delay(Duration::ZERO), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_config::ConfigSet;
    use std::time::{SystemTime, UNIX_EPOCH};
    use workspace::WorkspaceLayout;

    #[test]
    fn force_rules_prefer_the_app_over_all_windows() {
        let config: LiquidGlassConfig = ron::from_str(
            r#"(force_rules: [(app_id: "*", opacity: 0.9), (app_id: "org.gnome.Nautilus", opacity: 0.05), (app_id: "  ", opacity: 0.5)])"#,
        )
        .unwrap();
        let clamped = config.clamped();
        assert_eq!(clamped.force_rules.len(), 2);
        assert_eq!(clamped.force_opacity("org.gnome.nautilus"), Some(0.3));
        assert_eq!(clamped.force_opacity("firefox"), Some(0.9));
        assert_eq!(LiquidGlassConfig::default().force_opacity("firefox"), None);
        assert!(clamped.force_title_bars);
        assert!(!clamped.force_only_with_glass);
    }

    #[test]
    fn liquid_glass_reads_partial_ron_and_clamps() {
        let config: LiquidGlassConfig =
            ron::from_str("(enabled: true, refraction: 900.0, rim: NaN, blur: 200)").unwrap();
        let clamped = config.clamped();
        assert!(clamped.enabled);
        assert_eq!(clamped.refraction, LiquidGlassConfig::REFRACTION_RANGE.1);
        assert_eq!(clamped.rim, LiquidGlassConfig::default().rim);
        assert_eq!(clamped.bezel, LiquidGlassConfig::default().bezel);
        assert_eq!(clamped.blur, LiquidGlassConfig::MAX_BLUR);
        assert!(!LiquidGlassConfig::default().enabled);
    }

    #[test]
    fn effects_read_partial_ron_and_clamp() {
        let config: EffectsConfig =
            ron::from_str("(animation_speed: 9.0, on_battery: (backdrop_blur: true))").unwrap();
        let clamped = config.clamped();
        assert_eq!(clamped.animation_speed, 2.0);
        assert!(clamped.on_battery.enabled && clamped.on_battery.glass);
        assert!(clamped.on_battery.backdrop_blur);
        assert_eq!(clamped.window_animation, WindowAnimation::Pop);
        assert_eq!(clamped.close_animation, WindowAnimation::Pop);
        let nan = EffectsConfig {
            animation_speed: f64::NAN,
            ..Default::default()
        };
        assert_eq!(nan.clamped().animation_speed, 1.0);
    }

    #[test]
    fn scrolling_config_clamps_bad_values() {
        let mut config = ScrollingConfig {
            new_column_width: 0.1,
            focus_scroll_threshold: 3.0,
            ..Default::default()
        };
        assert_eq!(
            config.clamped_new_column_width(),
            ScrollingConfig::MIN_COLUMN_WIDTH
        );
        assert_eq!(config.clamped_focus_scroll_threshold(), 1.0);
        config.new_column_width = f64::NAN;
        config.focus_scroll_threshold = f64::INFINITY;
        assert_eq!(config.clamped_new_column_width(), 0.5);
        assert_eq!(config.clamped_focus_scroll_threshold(), 0.6);
    }

    #[test]
    fn width_rules_match_app_ids_case_insensitively() {
        let config = ScrollingConfig {
            width_rules: vec![
                WidthRule {
                    app_id: "org.kde.Kate".into(),
                    width: 0.9,
                },
                WidthRule {
                    app_id: "tiny".into(),
                    width: 0.05,
                },
                WidthRule {
                    app_id: String::new(),
                    width: 0.3,
                },
            ],
            ..Default::default()
        };
        assert_eq!(config.new_column_width_for("org.kde.kate"), 0.9);
        assert_eq!(
            config.new_column_width_for("tiny"),
            ScrollingConfig::MIN_COLUMN_WIDTH
        );
        assert_eq!(config.new_column_width_for(""), 0.5);
        assert_eq!(config.new_column_width_for("brave-browser"), 0.5);
    }

    #[test]
    fn scrolling_config_reads_rules_from_ron() {
        let config: ScrollingConfig = ron::from_str(
            "(centering: OnOverflow, width_rules: [(app_id: \"firefox\", width: 0.75)])",
        )
        .unwrap();
        assert_eq!(config.centering, CenteringPolicy::OnOverflow);
        assert_eq!(config.new_column_width_for("firefox"), 0.75);
        assert_eq!(config.offscreen_opacity, 1.0);
    }

    #[test]
    fn scrolling_config_reads_partial_ron() {
        let config: ScrollingConfig = ron::from_str("(new_column_width: 0.9)").unwrap();
        assert_eq!(config.new_column_width, 0.9);
        assert!(config.backdrop_blur);
        assert!(!config.focus_follows_scroll);
        assert_eq!(config.backdrop_blur_strength, 12);
        assert_eq!(config.window_opacity, 1.0);
    }

    #[test]
    fn opacity_rules_override_the_global_opacity() {
        let config: ScrollingConfig = ron::from_str(
            "(window_opacity: 0.85, opacity_rules: [(app_id: \"mpv\", opacity: 1.0), (app_id: \"Claude\", opacity: 0.1)])",
        )
        .unwrap();
        assert_eq!(config.window_opacity_for("MPV"), 1.0);
        assert_eq!(
            config.window_opacity_for("claude"),
            ScrollingConfig::MIN_WINDOW_OPACITY
        );
        assert_eq!(config.window_opacity_for("firefox"), 0.85);
        assert_eq!(config.window_opacity_for(""), 0.85);
    }

    #[test]
    fn blur_strength_and_window_opacity_are_clamped() {
        let config: ScrollingConfig =
            ron::from_str("(backdrop_blur_strength: 200, window_opacity: 0.05)").unwrap();
        assert_eq!(
            config.clamped_backdrop_blur_strength(),
            ScrollingConfig::MAX_BLUR_STRENGTH
        );
        assert_eq!(
            config.clamped_window_opacity(),
            ScrollingConfig::MIN_WINDOW_OPACITY
        );
        let config = ScrollingConfig {
            backdrop_blur_strength: 0,
            window_opacity: f64::NAN,
            ..Default::default()
        };
        assert_eq!(
            config.clamped_backdrop_blur_strength(),
            ScrollingConfig::MIN_BLUR_STRENGTH
        );
        assert_eq!(config.clamped_window_opacity(), 1.0);
    }

    #[test]
    fn tiling_engine_defaults_to_classic() {
        assert_eq!(TilingEngine::default(), TilingEngine::Classic);
    }

    #[test]
    fn tiling_engine_has_stable_ron_values() {
        assert_eq!(
            ron::ser::to_string(&TilingEngine::Classic).unwrap(),
            "Classic"
        );
        assert_eq!(
            ron::ser::to_string(&TilingEngine::Scrolling).unwrap(),
            "Scrolling"
        );
        assert_eq!(
            ron::from_str::<TilingEngine>("Classic").unwrap(),
            TilingEngine::Classic
        );
        assert_eq!(
            ron::from_str::<TilingEngine>("Scrolling").unwrap(),
            TilingEngine::Scrolling
        );
    }

    #[test]
    fn cosmic_comp_config_defaults_to_classic_tiling() {
        assert_eq!(
            CosmicCompConfig::default().tiling_engine,
            TilingEngine::Classic
        );
    }

    #[test]
    fn legacy_config_without_tiling_engine_uses_classic() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let config_root = std::env::temp_dir().join(format!(
            "cosmic-comp-config-test-{}-{unique}",
            std::process::id()
        ));
        let config = cosmic_config::Config::with_custom_path(
            "com.system76.CosmicComp",
            CosmicCompConfig::VERSION,
            config_root.clone(),
        )
        .unwrap();
        config.set("autotile", true).unwrap();

        let mut loaded = CosmicCompConfig::get_entry(&config).unwrap_or_else(|(_, config)| config);

        assert!(loaded.autotile);
        assert_eq!(loaded.tiling_engine, TilingEngine::Classic);
        assert!(
            loaded
                .set_tiling_engine(&config, TilingEngine::Scrolling)
                .unwrap()
        );
        let reloaded = CosmicCompConfig::get_entry(&config).unwrap_or_else(|(_, config)| config);
        assert_eq!(reloaded.tiling_engine, TilingEngine::Scrolling);
        std::fs::remove_dir_all(config_root).unwrap();
    }

    #[test]
    fn effective_workspace_layout_tracks_engine_and_restores_configuration() {
        assert_eq!(
            TilingEngine::Classic.effective_workspace_layout(WorkspaceLayout::Vertical),
            WorkspaceLayout::Vertical
        );
        assert_eq!(
            TilingEngine::Classic.effective_workspace_layout(WorkspaceLayout::Horizontal),
            WorkspaceLayout::Horizontal
        );
        assert_eq!(
            TilingEngine::Scrolling.effective_workspace_layout(WorkspaceLayout::Vertical),
            WorkspaceLayout::Vertical
        );
        assert_eq!(
            TilingEngine::Scrolling.effective_workspace_layout(WorkspaceLayout::Horizontal),
            WorkspaceLayout::Vertical
        );

        let configured = WorkspaceLayout::Horizontal;
        assert_eq!(
            TilingEngine::Scrolling.effective_workspace_layout(configured),
            WorkspaceLayout::Vertical
        );
        assert_eq!(
            TilingEngine::Classic.effective_workspace_layout(configured),
            configured
        );
    }

    #[test]
    fn indicator_style_reads_partial_ron_and_clamps() {
        let config: ScrollingConfig =
            ron::from_str("(indicator_style: (height: 99, width: 0.0, shape: Square))").unwrap();
        let style = config.indicator_style.clamped();
        assert_eq!(style.height, IndicatorStyle::HEIGHT_RANGE.1);
        assert_eq!(style.width, IndicatorStyle::WIDTH_RANGE.0);
        assert_eq!(style.shape, IndicatorShape::Square);
        assert!(style.track);
        assert_eq!(style.offset, 8);
    }
}
