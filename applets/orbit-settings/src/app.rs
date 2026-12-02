// SPDX-License-Identifier: GPL-3.0-only
use cosmic::ApplicationExt;

use crate::{
    apps::{AppsUpdate, open_apps},
    failure::Failure,
    fl,
    pages::{self, GlassGroup, Knob, Page},
    presets::Preset,
    profile,
    wallpaper::{self, Wallpaper, config as live},
};
use cosmic::{
    Core, Element, Task, app,
    cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry},
    cosmic_theme::CornerRadii,
    iced::{Alignment, Length, Subscription},
    theme,
    widget::{
        self, button, column, container, dropdown, icon, nav_bar, row, settings, slider, text,
    },
};
use cosmic_comp_config::{
    CenteringPolicy, CosmicCompConfig, EffectsConfig, ForceGlassRule, HotCorner, IndicatorShape,
    IndicatorStyle, LiquidGlassConfig, NewWindowPosition, OpacityRule, ScrollFocusSettle,
    ScrollingConfig, TilingEngine, WidthRule, WindowAnimation,
};
use orbit_applet_corners::config::{
    self as corners, APPLET_CONFIG_ID as CORNERS_ID, BarCorners, CornersConfig, THEME_CONFIG_IDS,
    Target, ThemeCorners,
};
use orbit_applet_glass::config::{APPLET_CONFIG_ID as GLASS_ID, GlassPrefs};
use tracing::error;

const APP_ID: &str = "com.studio72f.OrbitSettings";
const COMP_ID: &str = "com.system76.CosmicComp";
/// Orbit Settings' own config: only whether the welcome was finished.
const WELCOMED_KEY: &str = "welcomed";

const CENTERING: [CenteringPolicy; 3] = [
    CenteringPolicy::Lazy,
    CenteringPolicy::Always,
    CenteringPolicy::OnOverflow,
];
const SETTLES: [ScrollFocusSettle; 3] = [
    ScrollFocusSettle::Stay,
    ScrollFocusSettle::Reveal,
    ScrollFocusSettle::Center,
];
const HOT_CORNERS: [HotCorner; 5] = [
    HotCorner::Off,
    HotCorner::TopLeft,
    HotCorner::TopRight,
    HotCorner::BottomLeft,
    HotCorner::BottomRight,
];
const ENGINES: [TilingEngine; 2] = [TilingEngine::Scrolling, TilingEngine::Classic];
const SHAPES: [IndicatorShape; 2] = [IndicatorShape::Pill, IndicatorShape::Square];
const POSITIONS: [NewWindowPosition; 2] = [NewWindowPosition::AfterFocused, NewWindowPosition::End];
const ANIMATIONS: [WindowAnimation; 3] = [
    WindowAnimation::Off,
    WindowAnimation::Fade,
    WindowAnimation::Pop,
];
/// How many changes Undo can step back through.
const HISTORY_LIMIT: usize = 50;
/// Panel and menu opacity range, the Glass applet's.
const PANEL_OPACITY_RANGE: (f64, f64) = (0.0, 1.0);
/// Where Export writes and Import reads, under the home folder. The command
/// line takes any path.
const PROFILE_FILE: &str = "orbit-settings.ron";

/// Everything the app writes to. Only opened inside an Orbit session.
struct Writers {
    comp: Config,
    own: Option<Config>,
    bars: [Option<Config>; 2],
    themes: Vec<(&'static str, Config)>,
    corners_prefs: Option<Config>,
    files: Option<Config>,
    /// The Glass applet's own settings, where panel opacity is pinned.
    glass_prefs: Option<Config>,
}

pub struct App {
    core: Core,
    nav: nav_bar::Model,
    /// Set outside an Orbit session. Then nothing else is opened or shown.
    gate: Option<Failure>,
    writers: Option<Writers>,
    config: CosmicCompConfig,
    /// Corner radii by `Target::index()`.
    radii: [u32; 7],
    pins: CornersConfig,
    welcomed: bool,
    desktop: crate::desktop::FilesDesktop,
    bt_audio_sink: bool,
    bt_applying: bool,
    /// Glass groups that are open, like the applet's collapsible sections.
    open_groups: Vec<GlassGroup>,
    /// Set while a slider is held, so our own writes echoing back through the
    /// watcher don't pull the handle back.
    dragging: bool,
    failure: Option<Failure>,
    details_open: bool,
    width_options: Vec<String>,
    centering_options: Vec<String>,
    settle_options: Vec<String>,
    position_options: Vec<String>,
    shape_options: Vec<String>,
    engine_options: Vec<String>,
    corner_options: Vec<String>,
    /// The rule being added, if the add form is open.
    adding: Option<RuleKind>,
    typed_app: String,
    new_value: f64,
    /// App IDs of open windows, offered in the add form.
    open_apps: Vec<String>,
    animation_options: Vec<String>,
    close_options: Vec<String>,
    /// Earlier settings, newest last, for Undo.
    history: Vec<profile::Profile>,
    search: String,
    /// The Glass applet's settings: panel opacity and the theme's own maps.
    glass_prefs: GlassPrefs,
    /// Panel opacity slider position while held.
    panel_opacity: f64,
    wallpaper: Wallpaper,
    /// A short confirmation, such as where Export saved.
    notice: Option<String>,
    /// When the welcome picture started moving.
    demo_start: std::time::Instant,
    demo_now: std::time::Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    Width,
    Opacity,
    /// Blur (or glass) behind an app's windows. Lives in `liquid_glass`.
    Blur,
}

impl RuleKind {
    fn range(self) -> (f64, f64) {
        match self {
            RuleKind::Width => (ScrollingConfig::MIN_COLUMN_WIDTH, 1.0),
            RuleKind::Opacity => (ScrollingConfig::MIN_WINDOW_OPACITY, 1.0),
            RuleKind::Blur => LiquidGlassConfig::FORCE_OPACITY_RANGE,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Toggle {
    CenterLone,
    FocusFollowsScroll,
    Dim,
    Indicator,
    SwipeGlide,
    FocusFlash,
    SwipeOverview,
    SwipeSnap,
    IndicatorTrack,
    BackdropBlur,
    Glass,
    BlurTitleBars,
    BlurOnlyWithGlass,
    DesktopIcons,
    DesktopTrash,
    DesktopDrives,
    BluetoothAudioSink,
    RubberBand,
    GameMode,
    GameGlass,
    GameHotCorner,
    GameGestures,
    BatteryMode,
    BatteryGlass,
    BatteryBlur,
    BatteryAnimations,
    FrameOverlay,
    OwnPanelOpacity,
    WallpaperBattery,
    WallpaperFullscreen,
}

#[derive(Clone, Debug)]
pub enum Message {
    CompChanged(Box<CosmicCompConfig>),
    Width(usize),
    Centering(usize),
    Settle(usize),
    Position(usize),
    Toggle(Toggle, bool),
    Threshold(f64),
    BlurStrength(f64),
    WindowOpacity(f64),
    IndicatorShape(usize),
    DimAmount(f64),
    HotCorner(usize),
    Engine(usize),
    IndicatorHeight(f64),
    IndicatorWidth(f64),
    IndicatorOffset(f64),
    Glass(Knob, f64),
    /// A scrolling or glass slider was let go.
    Released,
    ToggleGroup(GlassGroup),
    Corner(Target, u32),
    CornerReleased(Target),
    RemoveWidthRule(String),
    RemoveOpacityRule(String),
    RemoveBlurRule(String),
    StartAdd(RuleKind),
    CancelAdd,
    TypedApp(String),
    PickApp(String),
    NewValue(f64),
    ConfirmAdd,
    Apps(AppsUpdate),
    FinishWelcome,
    Go(Page),
    ResetScrolling,
    ResetGlass,
    ToggleDetails,
    Report,
    Dismiss,
    BluetoothApplied(Result<(), String>),
    AnimationSpeed(f64),
    WindowAnimation(usize),
    CloseAnimation(usize),
    ResetEffects,
    Preset(Preset),
    Undo,
    Search(String),
    PanelOpacity(f64),
    PanelOpacityReleased,
    Export,
    Import,
    /// Read the live wallpaper's settings and last problem again.
    WallpaperPoll,
    WallpaperSource(usize),
    /// Ask for a file: a video, or a shader.
    WallpaperChoose(bool),
    WallpaperChosen(Result<Option<live::LiveSource>, String>),
    WallpaperFps(f64),
    WallpaperScale(f64),
    WallpaperReleased,
    /// A frame of the welcome picture.
    Tick(std::time::Instant),
}

impl App {
    fn page(&self) -> Page {
        self.nav
            .active_data::<Page>()
            .copied()
            .unwrap_or(Page::Scrolling)
    }

    fn go(&mut self, page: Page) {
        let found = self
            .nav
            .iter()
            .find(|id| self.nav.data::<Page>(*id) == Some(&page));
        if let Some(id) = found {
            self.nav.activate(id);
        }
    }

    fn fail(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.details_open = false;
    }

    fn save_scrolling(&mut self) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        if let Err(err) = w.comp.set("scrolling", &self.config.scrolling) {
            error!(?err, "Failed to write scrolling");
            self.fail(Failure::new(
                "ORB-P11",
                format!("{COMP_ID}/scrolling: {err}"),
            ));
        }
    }

    fn save_glass(&mut self) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        if let Err(err) = w.comp.set("liquid_glass", &self.config.liquid_glass) {
            error!(?err, "Failed to write liquid_glass");
            self.fail(Failure::new(
                "ORB-P12",
                format!("{COMP_ID}/liquid_glass: {err}"),
            ));
        }
    }

    fn save_rules(&mut self) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        if let Err(err) = w.comp.set("scrolling", &self.config.scrolling) {
            error!(?err, "Failed to write window rules");
            self.fail(Failure::new(
                "ORB-P16",
                format!("{COMP_ID}/scrolling: {err}"),
            ));
        }
    }

    fn save_effects(&mut self) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        if let Err(err) = w.comp.set("effects", &self.config.effects) {
            error!(?err, "Failed to write effects");
            self.fail(Failure::new("ORB-P11", format!("{COMP_ID}/effects: {err}")));
        }
    }

    fn save_engine(&mut self) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        if let Err(err) = w.comp.set("tiling_engine", self.config.tiling_engine) {
            error!(?err, "Failed to write tiling_engine");
            self.fail(Failure::new(
                "ORB-P11",
                format!("{COMP_ID}/tiling_engine: {err}"),
            ));
        }
    }

    /// The compositor settings Undo, presets and import cover.
    fn snapshot(&self) -> profile::Profile {
        profile::Profile {
            tiling_engine: Some(self.config.tiling_engine),
            scrolling: Some(self.config.scrolling.clone()),
            liquid_glass: Some(self.config.liquid_glass.clone()),
            effects: Some(self.config.effects.clone()),
        }
    }

    /// Put `p`'s keys in place and save them.
    fn restore(&mut self, p: profile::Profile) {
        let glass_was = self.config.liquid_glass.enabled;
        if let Some(v) = p.tiling_engine {
            self.config.tiling_engine = v;
        }
        if let Some(v) = p.scrolling.clone() {
            self.config.scrolling = v;
        }
        if let Some(v) = p.liquid_glass.clone() {
            self.config.liquid_glass = v;
        }
        if let Some(v) = p.effects.clone() {
            self.config.effects = v;
        }
        if let Some(w) = self.writers.as_ref()
            && let Err(e) = profile::apply(&w.comp, &p)
        {
            error!(
                code = e.code(),
                detail = e.detail(),
                "Failed to save settings"
            );
            self.fail(Failure::new(e.code(), e.detail()));
        }
        self.rebuild_width_options();
        if glass_was != self.config.liquid_glass.enabled && self.glass_prefs.opacity.is_some() {
            self.sync_panel_opacity();
        }
    }

    fn save_glass_prefs(&mut self) {
        if let Some(helper) = self.writers.as_ref().and_then(|w| w.glass_prefs.as_ref())
            && let Err(err) = self.glass_prefs.write_entry(helper)
        {
            error!(?err, "Failed to save the Glass applet's settings");
            self.fail(Failure::new("ORB-P24", format!("{GLASS_ID}: {err}")));
        }
    }

    /// Put the theme's panel and menu opacity where the settings say: the
    /// pinned value while glass is on, the theme's own otherwise. The same
    /// rule the Glass applet follows, so either can change it.
    fn sync_panel_opacity(&mut self) {
        use orbit_applet_glass::theme_alpha;
        let result = match (self.config.liquid_glass.enabled, self.glass_prefs.opacity) {
            (true, Some(alpha)) => {
                if self.glass_prefs.saved_dark.is_none() && self.glass_prefs.saved_light.is_none() {
                    let (dark, light) = theme_alpha::current_maps();
                    self.glass_prefs.saved_dark = dark;
                    self.glass_prefs.saved_light = light;
                    self.save_glass_prefs();
                }
                let map = theme_alpha::uniform(alpha);
                theme_alpha::apply(Some(map), Some(map))
            }
            _ => theme_alpha::apply(self.glass_prefs.saved_dark, self.glass_prefs.saved_light),
        };
        if let Err(e) = result {
            self.fail(Failure::new("ORB-P24", format!("{}: {}", e.code, e.detail)));
        }
    }

    /// The welcome picture holds still when animations are off.
    fn demo_still(&self) -> bool {
        self.config.effects.window_animation == WindowAnimation::Off
    }

    fn profile_path() -> Option<std::path::PathBuf> {
        std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(PROFILE_FILE))
    }

    /// Pin `value` for the Corners applet and write it where `target` lives.
    fn apply_corner(&mut self, target: Target, value: u32) {
        let Some(w) = self.writers.as_ref() else {
            return;
        };
        let mut failure = None;

        if let Some(i) = Target::BARS.iter().position(|t| *t == target) {
            if let Some(helper) = w.bars[i].as_ref()
                && let Err(err) = helper.set("border_radius", value)
            {
                error!(?err, ?target, "Failed to write border_radius");
                failure = Some(Failure::new(
                    "ORB-P14",
                    format!("{}: {err}", target.bar_config_id().unwrap_or("?")),
                ));
            }
        } else {
            for (id, helper) in &w.themes {
                let result = helper
                    .get::<CornerRadii>("corner_radii")
                    .and_then(|mut radii| {
                        let before = radii;
                        corners::set_token(&mut radii, target, value);
                        if radii == before {
                            Ok(())
                        } else {
                            helper.set("corner_radii", radii)
                        }
                    });
                if let Err(err) = result {
                    error!(?err, id, "Failed to write corner_radii");
                    failure.get_or_insert(Failure::new("ORB-P13", format!("{id}: {err}")));
                }
            }
        }

        if self.pins.pin(target) != Some(value) {
            self.pins.set_pin(target, Some(value));
            if let Some(helper) = w.corners_prefs.as_ref()
                && let Err(err) = self.pins.write_entry(helper)
            {
                error!(?err, "Failed to save corner pins");
                failure.get_or_insert(Failure::new("ORB-P15", format!("{CORNERS_ID}: {err}")));
            }
        }

        if let Some(f) = failure {
            self.fail(f);
        }
    }

    fn width_index(&self) -> usize {
        let w = self.config.scrolling.new_column_width;
        ScrollingConfig::NEW_COLUMN_WIDTH_PRESETS
            .iter()
            .position(|p| (p - w).abs() < 0.005)
            .unwrap_or(ScrollingConfig::NEW_COLUMN_WIDTH_PRESETS.len())
    }

    fn rebuild_width_options(&mut self) {
        let mut options: Vec<String> = ScrollingConfig::NEW_COLUMN_WIDTH_PRESETS
            .iter()
            .map(|p| percent(*p))
            .collect();
        if self.width_index() == options.len() {
            options.push(fl!(
                "custom-width",
                value = percent(self.config.scrolling.new_column_width)
            ));
        }
        self.width_options = options;
    }

    // ---------- views ----------

    fn failure_view(&self, failure: &Failure, dismissable: bool) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        let (headline, description, why) = failure.texts();
        let (chevron, label) = if self.details_open {
            ("go-up-symbolic", fl!("view-less"))
        } else {
            ("go-down-symbolic", fl!("view-more"))
        };
        let mut col = column::with_capacity(6)
            .spacing(spacing.space_xs)
            .push(text::title4(headline))
            .push(text::body(description))
            .push(
                button::text(label)
                    .trailing_icon(icon::from_name(chevron).size(16))
                    .on_press(Message::ToggleDetails),
            );
        if self.details_open {
            col = col.push(
                container(
                    column::with_capacity(3)
                        .spacing(spacing.space_xxxs)
                        .push(text::caption(why))
                        .push(text::caption(fl!("error-code", code = failure.code)))
                        .push(text::caption(failure.detail.clone())),
                )
                .padding(spacing.space_s)
                .width(Length::Fill)
                .class(theme::Container::Card),
            );
        }
        let mut buttons = row::with_capacity(2)
            .spacing(spacing.space_xs)
            .align_y(Alignment::Center)
            .push(button::standard(fl!("report")).on_press(Message::Report));
        if dismissable {
            buttons = buttons.push(button::text(fl!("dismiss")).on_press(Message::Dismiss));
        }
        col.push(buttons)
            .push(text::caption(fl!("report-note")))
            .into()
    }

    fn gate_view<'a>(&'a self, failure: &'a Failure) -> Element<'a, Message> {
        let spacing = theme::active().cosmic().spacing;
        container(
            column::with_capacity(2)
                .spacing(spacing.space_m)
                .max_width(560)
                .push(
                    icon::from_name("dialog-information-symbolic")
                        .size(48)
                        .icon(),
                )
                .push(self.failure_view(failure, false)),
        )
        .center(Length::Fill)
        .padding(spacing.space_l)
        .into()
    }

    #[allow(clippy::too_many_arguments)]
    fn slider_item<'a>(
        title: String,
        note: Option<String>,
        value_label: String,
        range: (f64, f64),
        value: f64,
        step: f64,
        on_change: impl Fn(f64) -> Message + 'a,
        on_release: Message,
    ) -> Element<'a, Message> {
        let spacing = theme::active().cosmic().spacing;
        let mut heading = column::with_capacity(2).push(text::body(title));
        if let Some(note) = note {
            heading = heading.push(text::caption(note));
        }
        column::with_capacity(2)
            .spacing(spacing.space_xxs)
            .push(
                row::with_capacity(2)
                    .spacing(spacing.space_s)
                    .align_y(Alignment::Center)
                    .push(heading.width(Length::Fill))
                    .push(text::body(value_label)),
            )
            .push(
                slider(range.0..=range.1, value, on_change)
                    .step(step)
                    .on_release(on_release)
                    .width(Length::Fill),
            )
            .into()
    }

    fn feel_section(&self) -> settings::Section<'_, Message> {
        let s = &self.config.scrolling;
        let centering = CENTERING.iter().position(|c| *c == s.centering);
        settings::section()
            .add(settings::item(
                fl!("new-window-width"),
                dropdown(
                    &self.width_options,
                    Some(self.width_index()),
                    Message::Width,
                ),
            ))
            .add(
                settings::item::builder(fl!("centering"))
                    .description(fl!("centering-note"))
                    .control(dropdown(
                        &self.centering_options,
                        centering,
                        Message::Centering,
                    )),
            )
            .add(
                settings::item::builder(fl!("focus-follows-scroll"))
                    .description(fl!("focus-follows-scroll-note"))
                    .toggler(s.focus_follows_scroll, |v| {
                        Message::Toggle(Toggle::FocusFollowsScroll, v)
                    }),
            )
    }

    fn welcome_view(&self) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        let mut moves = settings::section();
        for (title, keys) in pages::moves() {
            moves = moves.add(settings::item(title, text::body(keys)));
        }
        let new = settings::section().title(fl!("whats-new")).add(
            settings::item_row(vec![
                text::body(fl!("whats-new-glass"))
                    .width(Length::Fill)
                    .into(),
                button::standard(fl!("whats-new-try"))
                    .on_press(Message::Go(Page::Appearance))
                    .into(),
            ])
            .spacing(spacing.space_s),
        );
        settings::view_column(vec![
            column::with_capacity(2)
                .spacing(spacing.space_xxs)
                .push(text::title2(fl!("welcome-title")))
                .push(text::body(fl!("welcome-body")))
                .into(),
            container(crate::demo::view(
                self.demo_now.duration_since(self.demo_start).as_secs_f32(),
                self.demo_still(),
            ))
            .center_x(Length::Fill)
            .into(),
            moves.into(),
            self.feel_section().title(fl!("welcome-feel")).into(),
            text::caption(fl!("welcome-feel-note")).into(),
            row::with_capacity(2)
                .spacing(spacing.space_s)
                .align_y(Alignment::Center)
                .push(button::suggested(fl!("welcome-done")).on_press(Message::FinishWelcome))
                .push(text::caption(fl!("welcome-more")))
                .into(),
            new.into(),
        ])
        .into()
    }

    fn scrolling_view(&self) -> Element<'_, Message> {
        let s = &self.config.scrolling;
        let position = POSITIONS.iter().position(|p| *p == s.new_window_position);
        let engine = ENGINES.iter().position(|e| *e == self.config.tiling_engine);
        let layout = settings::section()
            .title(fl!("section-layout"))
            .add(
                settings::item::builder(fl!("tiling-engine"))
                    .description(fl!("tiling-engine-note"))
                    .control(dropdown(&self.engine_options, engine, Message::Engine)),
            )
            .add(
                settings::item::builder(fl!("hot-corner"))
                    .description(fl!("hot-corner-note"))
                    .control(dropdown(
                        &self.corner_options,
                        HOT_CORNERS.iter().position(|c| *c == s.hot_corner),
                        Message::HotCorner,
                    )),
            )
            .add(
                settings::item::builder(fl!("centering"))
                    .description(fl!("centering-note"))
                    .control(dropdown(
                        &self.centering_options,
                        CENTERING.iter().position(|c| *c == s.centering),
                        Message::Centering,
                    )),
            )
            .add(
                settings::item::builder(fl!("center-single-column"))
                    .toggler(s.center_single_column, |v| {
                        Message::Toggle(Toggle::CenterLone, v)
                    }),
            )
            .add(
                settings::item::builder(fl!("dim-offscreen"))
                    .toggler(s.offscreen_opacity < 1.0, |v| {
                        Message::Toggle(Toggle::Dim, v)
                    }),
            )
            .add_maybe((s.offscreen_opacity < 1.0).then(|| {
                Self::slider_item(
                    fl!("dim-amount"),
                    None,
                    percent(1.0 - s.offscreen_opacity),
                    (0.05, 0.8),
                    1.0 - s.offscreen_opacity,
                    0.05,
                    Message::DimAmount,
                    Message::Released,
                )
            }))
            .add(
                settings::item::builder(fl!("position-indicator"))
                    .description(fl!("position-indicator-note"))
                    .toggler(s.position_indicator, |v| {
                        Message::Toggle(Toggle::Indicator, v)
                    }),
            );
        let mut bar = settings::section().title(fl!("section-position-bar"));
        if s.position_indicator {
            let st = s.indicator_style;
            let shape = SHAPES.iter().position(|x| *x == st.shape);
            let (h0, h1) = IndicatorStyle::HEIGHT_RANGE;
            let (o0, o1) = IndicatorStyle::OFFSET_RANGE;
            bar = bar
                .add(settings::item(
                    fl!("bar-shape"),
                    dropdown(&self.shape_options, shape, Message::IndicatorShape),
                ))
                .add(
                    settings::item::builder(fl!("bar-track"))
                        .description(fl!("bar-track-note"))
                        .toggler(st.track, |v| Message::Toggle(Toggle::IndicatorTrack, v)),
                )
                .add(Self::slider_item(
                    fl!("bar-height"),
                    None,
                    format!("{} px", st.height),
                    (h0 as f64, h1 as f64),
                    st.height as f64,
                    1.0,
                    Message::IndicatorHeight,
                    Message::Released,
                ))
                .add(Self::slider_item(
                    fl!("bar-width"),
                    Some(fl!("bar-width-note")),
                    percent(st.width),
                    IndicatorStyle::WIDTH_RANGE,
                    st.width,
                    0.05,
                    Message::IndicatorWidth,
                    Message::Released,
                ))
                .add(Self::slider_item(
                    fl!("bar-offset"),
                    None,
                    format!("{} px", st.offset),
                    (o0 as f64, o1 as f64),
                    st.offset as f64,
                    1.0,
                    Message::IndicatorOffset,
                    Message::Released,
                ));
        }
        let new_windows = settings::section()
            .title(fl!("section-new-windows"))
            .add(settings::item(
                fl!("new-window-width"),
                dropdown(
                    &self.width_options,
                    Some(self.width_index()),
                    Message::Width,
                ),
            ))
            .add(settings::item(
                fl!("new-window-position"),
                dropdown(&self.position_options, position, Message::Position),
            ));
        let mut focus = settings::section().title(fl!("section-focus")).add(
            settings::item::builder(fl!("swipe-glide"))
                .description(fl!("swipe-glide-note"))
                .toggler(s.swipe_glide, |v| Message::Toggle(Toggle::SwipeGlide, v)),
        );
        focus = focus.add(
            settings::item::builder(fl!("swipe-overview"))
                .description(fl!("swipe-overview-note"))
                .toggler(s.swipe_overview, |v| {
                    Message::Toggle(Toggle::SwipeOverview, v)
                }),
        );
        focus = focus.add(
            settings::item::builder(fl!("focus-flash"))
                .description(fl!("focus-flash-note"))
                .toggler(s.focus_flash, |v| Message::Toggle(Toggle::FocusFlash, v)),
        );
        if s.swipe_glide {
            focus = focus.add(
                settings::item::builder(fl!("swipe-snap"))
                    .description(fl!("swipe-snap-note"))
                    .toggler(s.swipe_snap, |v| Message::Toggle(Toggle::SwipeSnap, v)),
            );
        }
        focus = focus.add(
            settings::item::builder(fl!("focus-follows-scroll"))
                .description(fl!("focus-follows-scroll-note"))
                .toggler(s.focus_follows_scroll, |v| {
                    Message::Toggle(Toggle::FocusFollowsScroll, v)
                }),
        );
        if s.focus_follows_scroll {
            focus = focus.add(Self::slider_item(
                fl!("focus-scroll-threshold"),
                None,
                percent(s.focus_scroll_threshold),
                (0.1, 1.0),
                s.focus_scroll_threshold,
                0.05,
                Message::Threshold,
                Message::Released,
            ));
            // A glide already settles the strip, so this only applies without it.
            if !s.swipe_glide {
                focus = focus.add(
                    settings::item::builder(fl!("scroll-focus-settle"))
                        .description(fl!("scroll-focus-settle-note"))
                        .control(dropdown(
                            &self.settle_options,
                            SETTLES.iter().position(|v| *v == s.scroll_focus_settle),
                            Message::Settle,
                        )),
                );
            }
        }
        let mut children: Vec<Element<'_, Message>> = vec![layout.into()];
        if s.position_indicator {
            children.push(bar.into());
        }
        children.push(new_windows.into());
        children.push(focus.into());
        children.push(
            row::with_capacity(1)
                .push(button::standard(fl!("reset-scrolling")).on_press(Message::ResetScrolling))
                .into(),
        );
        settings::view_column(children).into()
    }

    /// Starting points. Each sets a few settings together; every one of them
    /// stays on its own page to change afterwards.
    fn presets_section(&self) -> settings::Section<'_, Message> {
        let mut section = settings::section().title(fl!("section-presets"));
        for preset in Preset::ALL {
            let in_use = preset.matches(&self.config);
            let button = if in_use {
                button::standard(fl!("preset-in-use"))
            } else {
                button::standard(fl!("preset-use")).on_press(Message::Preset(preset))
            };
            section = section.add(
                settings::item::builder(preset.title())
                    .description(preset.note())
                    .control(button),
            );
        }
        section
    }

    fn effects_view(&self) -> Element<'_, Message> {
        let e = &self.config.effects;
        let s = &self.config.scrolling;
        let motion = settings::section()
            .title(fl!("section-motion"))
            .add(Self::slider_item(
                fl!("animation-speed"),
                Some(fl!("animation-speed-note")),
                format!("{:.1}×", e.animation_speed),
                EffectsConfig::ANIMATION_SPEED_RANGE,
                e.animation_speed,
                0.1,
                Message::AnimationSpeed,
                Message::Released,
            ))
            .add(
                settings::item::builder(fl!("window-animation"))
                    .description(fl!("window-animation-note"))
                    .control(dropdown(
                        &self.animation_options,
                        ANIMATIONS.iter().position(|a| *a == e.window_animation),
                        Message::WindowAnimation,
                    )),
            )
            .add(
                settings::item::builder(fl!("close-animation"))
                    .description(fl!("close-animation-note"))
                    .control(dropdown(
                        &self.close_options,
                        ANIMATIONS.iter().position(|a| *a == e.close_animation),
                        Message::CloseAnimation,
                    )),
            )
            .add(
                settings::item::builder(fl!("rubber-band"))
                    .description(fl!("rubber-band-note"))
                    .toggler(s.rubber_band, |v| Message::Toggle(Toggle::RubberBand, v)),
            );
        let f = e.fullscreen;
        let mut game = settings::section().title(fl!("section-game-mode")).add(
            settings::item::builder(fl!("game-mode"))
                .description(fl!("game-mode-note"))
                .toggler(f.enabled, |v| Message::Toggle(Toggle::GameMode, v)),
        );
        if f.enabled {
            game = game
                .add(
                    settings::item::builder(fl!("game-glass"))
                        .toggler(f.glass, |v| Message::Toggle(Toggle::GameGlass, v)),
                )
                .add(
                    settings::item::builder(fl!("game-hot-corner"))
                        .toggler(f.hot_corner, |v| Message::Toggle(Toggle::GameHotCorner, v)),
                )
                .add(
                    settings::item::builder(fl!("game-gestures"))
                        .description(fl!("game-gestures-note"))
                        .toggler(f.gestures, |v| Message::Toggle(Toggle::GameGestures, v)),
                );
        }
        let b = e.on_battery;
        let mut battery = settings::section().title(fl!("section-battery")).add(
            settings::item::builder(fl!("battery-mode"))
                .description(fl!("battery-mode-note"))
                .toggler(b.enabled, |v| Message::Toggle(Toggle::BatteryMode, v)),
        );
        if b.enabled {
            battery = battery
                .add(
                    settings::item::builder(fl!("battery-glass"))
                        .toggler(b.glass, |v| Message::Toggle(Toggle::BatteryGlass, v)),
                )
                .add(
                    settings::item::builder(fl!("battery-blur"))
                        .toggler(b.backdrop_blur, |v| Message::Toggle(Toggle::BatteryBlur, v)),
                )
                .add(
                    settings::item::builder(fl!("battery-animations")).toggler(b.animations, |v| {
                        Message::Toggle(Toggle::BatteryAnimations, v)
                    }),
                );
        }
        let diagnostics = settings::section().title(fl!("section-diagnostics")).add(
            settings::item::builder(fl!("frame-overlay"))
                .description(fl!("frame-overlay-note"))
                .toggler(e.frame_overlay, |v| {
                    Message::Toggle(Toggle::FrameOverlay, v)
                }),
        );
        settings::view_column(vec![
            self.presets_section().into(),
            motion.into(),
            game.into(),
            battery.into(),
            diagnostics.into(),
            row::with_capacity(1)
                .push(button::standard(fl!("reset-effects")).on_press(Message::ResetEffects))
                .into(),
        ])
        .into()
    }

    fn search_box(&self, width: Length) -> Element<'_, Message> {
        let mut input = widget::search_input(fl!("search-placeholder"), &self.search)
            .on_input(Message::Search)
            .width(width);
        if !self.search.is_empty() {
            input = input.on_clear(Message::Search(String::new()));
        }
        input.into()
    }

    fn search_view(&self) -> Element<'_, Message> {
        let hits = pages::search(&self.search);
        if hits.is_empty() {
            return settings::view_column(vec![
                text::body(fl!("search-none", query = self.search.trim().to_owned())).into(),
            ])
            .into();
        }
        let mut section = settings::section();
        for (name, page) in hits {
            section = section.add(settings::item(
                name,
                button::text(page.title())
                    .trailing_icon(icon::from_name("go-next-symbolic").size(16))
                    .on_press(Message::Go(page)),
            ));
        }
        settings::view_column(vec![section.into()]).into()
    }

    fn appearance_view(&self) -> Element<'_, Message> {
        let s = &self.config.scrolling;
        let g = &self.config.liquid_glass;
        let d = &self.desktop;
        let desktop = settings::section()
            .title(fl!("section-desktop"))
            .add(
                settings::item::builder(fl!("desktop-icons"))
                    .description(fl!("desktop-icons-note"))
                    .toggler(d.show_content, |v| Message::Toggle(Toggle::DesktopIcons, v)),
            )
            .add(
                settings::item::builder(fl!("desktop-trash"))
                    .toggler(d.show_trash, |v| Message::Toggle(Toggle::DesktopTrash, v)),
            )
            .add(
                settings::item::builder(fl!("desktop-drives"))
                    .toggler(d.show_mounted_drives, |v| {
                        Message::Toggle(Toggle::DesktopDrives, v)
                    }),
            );
        let mut blur = settings::section().title(fl!("section-blur")).add(
            settings::item::builder(fl!("backdrop-blur")).toggler(s.backdrop_blur, |v| {
                Message::Toggle(Toggle::BackdropBlur, v)
            }),
        );
        if s.backdrop_blur {
            blur = blur.add(Self::slider_item(
                fl!("blur-strength"),
                None,
                s.backdrop_blur_strength.to_string(),
                (
                    ScrollingConfig::MIN_BLUR_STRENGTH as f64,
                    ScrollingConfig::MAX_BLUR_STRENGTH as f64,
                ),
                s.backdrop_blur_strength as f64,
                1.0,
                Message::BlurStrength,
                Message::Released,
            ));
        }
        blur = blur.add(Self::slider_item(
            fl!("window-opacity"),
            Some(fl!("window-opacity-note")),
            percent(s.window_opacity),
            (ScrollingConfig::MIN_WINDOW_OPACITY, 1.0),
            s.window_opacity,
            0.01,
            Message::WindowOpacity,
            Message::Released,
        ));

        let mut glass = settings::section().title(fl!("section-glass")).add(
            settings::item::builder(fl!("liquid-glass"))
                .description(fl!("liquid-glass-note"))
                .toggler(g.enabled, |v| Message::Toggle(Toggle::Glass, v)),
        );
        if g.enabled {
            let own = self.glass_prefs.opacity.is_some();
            glass = glass.add(
                settings::item::builder(fl!("panel-opacity-own"))
                    .description(fl!("panel-opacity-own-note"))
                    .toggler(own, |v| Message::Toggle(Toggle::OwnPanelOpacity, v)),
            );
            if own {
                glass = glass.add(Self::slider_item(
                    fl!("panel-opacity"),
                    Some(fl!("panel-opacity-note")),
                    percent(self.panel_opacity),
                    PANEL_OPACITY_RANGE,
                    self.panel_opacity,
                    0.01,
                    Message::PanelOpacity,
                    Message::PanelOpacityReleased,
                ));
            }
        }
        let mut groups: Vec<Element<'_, Message>> = Vec::new();
        if g.enabled {
            for group in GlassGroup::ALL {
                let open = self.open_groups.contains(&group);
                let chevron = if open {
                    "go-up-symbolic"
                } else {
                    "go-down-symbolic"
                };
                let header = row::with_capacity(2)
                    .align_y(Alignment::Center)
                    .push(text::heading(group.title()).width(Length::Fill))
                    .push(widget::tooltip(
                        button::icon(icon::from_name(chevron))
                            .on_press(Message::ToggleGroup(group)),
                        text::body(if open {
                            fl!("collapse-group", group = group.title())
                        } else {
                            fl!("expand-group", group = group.title())
                        }),
                        widget::tooltip::Position::Bottom,
                    ));
                let mut section = settings::section().header(header);
                if open {
                    for &knob in group.knobs() {
                        let value = knob.get(g);
                        section = section.add(Self::slider_item(
                            knob.title(),
                            Some(knob.note()),
                            knob.display(value),
                            knob.range(),
                            value,
                            knob.step(),
                            move |v| Message::Glass(knob, v),
                            Message::Released,
                        ));
                    }
                }
                groups.push(section.into());
            }
        }
        let mut children: Vec<Element<'_, Message>> =
            vec![desktop.into(), blur.into(), glass.into()];
        children.extend(groups);
        children.push(self.blur_rules_section().into());
        children.push(
            row::with_capacity(1)
                .push(button::standard(fl!("reset-glass")).on_press(Message::ResetGlass))
                .into(),
        );
        settings::view_column(children).into()
    }

    /// Blur or glass behind chosen apps, whether or not they ask for it.
    fn blur_rules_section(&self) -> settings::Section<'_, Message> {
        let g = &self.config.liquid_glass;
        let mut section = settings::section().header(Self::rules_header(
            fl!("section-blur-rules"),
            RuleKind::Blur,
        ));
        if self.adding == Some(RuleKind::Blur) {
            section = section.add(self.add_form(RuleKind::Blur));
        }
        if g.force_rules.is_empty() && self.adding != Some(RuleKind::Blur) {
            section = section.add(settings::item_row(vec![
                text::body(fl!("blur-rules-empty")).into(),
            ]));
        }
        for rule in &g.force_rules {
            let name = if rule.app_id == LiquidGlassConfig::ALL_WINDOWS {
                fl!("all-windows")
            } else {
                rule.app_id.clone()
            };
            section = section.add(settings::item(
                name,
                row::with_capacity(2)
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(text::body(percent(rule.opacity)))
                    .push(
                        button::text(fl!("remove"))
                            .on_press(Message::RemoveBlurRule(rule.app_id.clone())),
                    ),
            ));
        }
        if !g.force_rules.is_empty() {
            section = section
                .add(
                    settings::item::builder(fl!("blur-title-bars"))
                        .description(fl!("blur-title-bars-note"))
                        .toggler(g.force_title_bars, |v| {
                            Message::Toggle(Toggle::BlurTitleBars, v)
                        }),
                )
                .add(
                    settings::item::builder(fl!("blur-only-with-glass"))
                        .description(fl!("blur-only-with-glass-note"))
                        .toggler(g.force_only_with_glass, |v| {
                            Message::Toggle(Toggle::BlurOnlyWithGlass, v)
                        }),
                );
        }
        section
    }

    /// A live wallpaper problem, shown only on its own page.
    fn wallpaper_failure(&self) -> Option<Failure> {
        if self.page() != Page::Wallpaper {
            return None;
        }
        if !wallpaper::installed() {
            return Some(Failure::new("ORB-P28", "no orbit-wallpaper command"));
        }
        self.wallpaper.failure.clone()
    }

    fn wallpaper_view(&self) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        let w = &self.wallpaper;
        let mut children: Vec<Element<'_, Message>> = Vec::new();
        // One card at a time: a failure to save already shows above.
        if self.failure.is_none()
            && let Some(f) = self.wallpaper_failure()
        {
            children.push(
                container(self.failure_view(&f, false))
                    .padding(spacing.space_s)
                    .width(Length::Fill)
                    .class(theme::Container::Card)
                    .into(),
            );
        }
        if !wallpaper::installed() || w.writer.is_none() {
            return settings::view_column(children).into();
        }
        children.push(text::body(fl!("wallpaper-intro")).into());
        children.push(
            settings::section()
                .add(settings::item(
                    fl!("wallpaper-playing"),
                    dropdown(&w.names, Some(w.selected()), Message::WallpaperSource),
                ))
                .into(),
        );
        children.push(
            settings::section()
                .title(fl!("section-own-file"))
                .add(
                    settings::item::builder(fl!("wallpaper-video"))
                        .description(fl!("wallpaper-video-note"))
                        .control(
                            button::standard(fl!("wallpaper-choose"))
                                .on_press(Message::WallpaperChoose(true)),
                        ),
                )
                .add(
                    settings::item::builder(fl!("wallpaper-shader"))
                        .description(fl!("wallpaper-shader-note"))
                        .control(
                            button::standard(fl!("wallpaper-choose"))
                                .on_press(Message::WallpaperChoose(false)),
                        ),
                )
                .into(),
        );
        // Videos keep their own rate and use every pixel.
        if !matches!(w.live.source, Some(live::LiveSource::Video(_))) {
            children.push(
                settings::section()
                    .title(fl!("section-wallpaper-shaders"))
                    .add(Self::slider_item(
                        fl!("wallpaper-fps"),
                        None,
                        w.live.fps.to_string(),
                        (1.0, 144.0),
                        f64::from(w.live.fps),
                        1.0,
                        Message::WallpaperFps,
                        Message::WallpaperReleased,
                    ))
                    .add(Self::slider_item(
                        fl!("wallpaper-scale"),
                        Some(fl!("wallpaper-scale-note")),
                        percent(f64::from(w.live.render_scale)),
                        (0.25, 1.0),
                        f64::from(w.live.render_scale),
                        0.05,
                        Message::WallpaperScale,
                        Message::WallpaperReleased,
                    ))
                    .into(),
            );
        }
        children.push(
            settings::section()
                .title(fl!("section-wallpaper-pause"))
                .add(
                    settings::item::builder(fl!("wallpaper-battery"))
                        .toggler(w.live.pause_on_battery, |v| {
                            Message::Toggle(Toggle::WallpaperBattery, v)
                        }),
                )
                .add(
                    settings::item::builder(fl!("wallpaper-fullscreen"))
                        .toggler(w.live.pause_when_fullscreen, |v| {
                            Message::Toggle(Toggle::WallpaperFullscreen, v)
                        }),
                )
                .into(),
        );
        settings::view_column(children).into()
    }

    /// Save one live wallpaper setting, then show what's really stored.
    fn save_wallpaper<T: serde::Serialize>(&mut self, key: &str, value: T) {
        if let Err(f) = self.wallpaper.save(key, value) {
            self.fail(f);
        }
        self.wallpaper.refresh();
    }

    fn corner_row(&self, target: Target) -> Element<'_, Message> {
        let (title, note) = match target {
            Target::Dock => (fl!("corner-dock"), None),
            Target::Panel => (fl!("corner-panel"), None),
            Target::Buttons => (fl!("corner-buttons"), Some(fl!("corner-buttons-note"))),
            Target::Popups => (fl!("corner-popups"), None),
            Target::Windows => (fl!("corner-windows"), Some(fl!("corner-windows-note"))),
            Target::AppletPopups => (
                fl!("corner-applet-popups"),
                Some(fl!("corner-applet-popups-note")),
            ),
            Target::Cards => (fl!("corner-cards"), Some(fl!("corner-cards-note"))),
        };
        let radius = self.radii[target.index()];
        let label = if corners::is_pill(radius) {
            fl!("pill")
        } else {
            format!("{radius} px")
        };
        Self::slider_item(
            title,
            note,
            label,
            (0.0, corners::slider_top(target) as f64),
            corners::slider_pos(radius) as f64,
            1.0,
            move |v| Message::Corner(target, corners::from_slider(target, v.round() as u32)),
            Message::CornerReleased(target),
        )
    }

    fn corners_view(&self) -> Element<'_, Message> {
        let mut bars = settings::section().title(fl!("section-bars"));
        for t in Target::BARS {
            bars = bars.add(self.corner_row(t));
        }
        let mut theme_section = settings::section().title(fl!("section-theme"));
        for t in Target::THEME {
            theme_section = theme_section.add(self.corner_row(t));
        }
        settings::view_column(vec![
            text::body(fl!("corners-note")).into(),
            bars.into(),
            theme_section.into(),
        ])
        .into()
    }

    fn rules_header(title: String, kind: RuleKind) -> Element<'static, Message> {
        row::with_capacity(2)
            .align_y(Alignment::Center)
            .push(text::heading(title).width(Length::Fill))
            .push(widget::tooltip(
                button::icon(icon::from_name("list-add-symbolic"))
                    .on_press(Message::StartAdd(kind)),
                text::body(match kind {
                    RuleKind::Width => fl!("add-width-rule"),
                    RuleKind::Opacity => fl!("add-opacity-rule"),
                    RuleKind::Blur => fl!("add-blur-rule"),
                }),
                widget::tooltip::Position::Bottom,
            ))
            .into()
    }

    /// Pick an open app or type its ID, set the value, then add.
    fn add_form(&self, kind: RuleKind) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        let mut form = column::with_capacity(5).spacing(spacing.space_xs);
        if kind == RuleKind::Blur {
            let all = self.typed_app == LiquidGlassConfig::ALL_WINDOWS;
            let chip = if all {
                button::suggested(fl!("all-windows"))
            } else {
                button::standard(fl!("all-windows"))
            };
            form = form.push(
                row::with_capacity(2)
                    .spacing(spacing.space_xs)
                    .align_y(Alignment::Center)
                    .push(chip.on_press(Message::PickApp(LiquidGlassConfig::ALL_WINDOWS.into())))
                    .push(text::caption(fl!("all-windows-note"))),
            );
        }
        if !self.open_apps.is_empty() {
            let mut chips = row::with_capacity(self.open_apps.len()).spacing(spacing.space_xxs);
            for id in &self.open_apps {
                let chosen = self.typed_app.eq_ignore_ascii_case(id);
                let chip = if chosen {
                    button::suggested(id.clone())
                } else {
                    button::standard(id.clone())
                };
                chips = chips.push(chip.on_press(Message::PickApp(id.clone())));
            }
            form = form
                .push(text::caption(fl!("open-apps")))
                .push(widget::scrollable::horizontal(chips));
        }
        let (min, max) = kind.range();
        let (label, title) = match kind {
            RuleKind::Width => (fl!("rule-width"), fl!("add-width-rule")),
            RuleKind::Opacity => (fl!("rule-opacity"), fl!("add-opacity-rule")),
            RuleKind::Blur => (fl!("rule-blur-opacity"), fl!("add-blur-rule")),
        };
        let can_add = !self.typed_app.trim().is_empty();
        form.push(
            widget::text_input(fl!("app-id-placeholder"), &self.typed_app)
                .label(fl!("app-id"))
                .on_input(Message::TypedApp)
                .on_submit(|_| Message::ConfirmAdd),
        )
        .push(Self::slider_item(
            label,
            None,
            percent(self.new_value),
            (min, max),
            self.new_value,
            0.01,
            Message::NewValue,
            Message::NewValue(self.new_value),
        ))
        .push(
            row::with_capacity(2)
                .spacing(spacing.space_xs)
                .push(
                    button::suggested(title).on_press_maybe(can_add.then_some(Message::ConfirmAdd)),
                )
                .push(button::text(fl!("cancel")).on_press(Message::CancelAdd)),
        )
        .into()
    }

    fn rules_view(&self) -> Element<'_, Message> {
        let s = &self.config.scrolling;
        let mut widths = settings::section().header(Self::rules_header(
            fl!("section-width-rules"),
            RuleKind::Width,
        ));
        if self.adding == Some(RuleKind::Width) {
            widths = widths.add(self.add_form(RuleKind::Width));
        }
        if s.width_rules.is_empty() && self.adding != Some(RuleKind::Width) {
            widths = widths.add(settings::item_row(vec![
                text::body(fl!("width-rules-empty")).into(),
            ]));
        }
        for rule in &s.width_rules {
            widths = widths.add(settings::item(
                rule.app_id.clone(),
                row::with_capacity(2)
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(text::body(percent(rule.width)))
                    .push(
                        button::text(fl!("remove"))
                            .on_press(Message::RemoveWidthRule(rule.app_id.clone())),
                    ),
            ));
        }
        let mut opacity = settings::section().header(Self::rules_header(
            fl!("section-opacity-rules"),
            RuleKind::Opacity,
        ));
        if self.adding == Some(RuleKind::Opacity) {
            opacity = opacity.add(self.add_form(RuleKind::Opacity));
        }
        if s.opacity_rules.is_empty() && self.adding != Some(RuleKind::Opacity) {
            opacity = opacity.add(settings::item_row(vec![
                text::body(fl!("opacity-rules-empty")).into(),
            ]));
        }
        for rule in &s.opacity_rules {
            opacity = opacity.add(settings::item(
                rule.app_id.clone(),
                row::with_capacity(2)
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(text::body(percent(rule.opacity)))
                    .push(
                        button::text(fl!("remove"))
                            .on_press(Message::RemoveOpacityRule(rule.app_id.clone())),
                    ),
            ));
        }
        settings::view_column(vec![
            text::body(fl!("rules-intro")).into(),
            widths.into(),
            opacity.into(),
        ])
        .into()
    }

    fn shortcuts_view(&self) -> Element<'_, Message> {
        let mut children: Vec<Element<'_, Message>> =
            vec![text::body(fl!("shortcuts-intro")).into()];
        for (title, items) in pages::shortcuts() {
            let mut section = settings::section().title(title);
            for (what, keys) in items {
                section = section.add(settings::item(what, text::body(keys)));
            }
            children.push(section.into());
        }
        settings::view_column(children).into()
    }

    fn bluetooth_view(&self) -> Element<'_, Message> {
        let item = settings::item::builder(fl!("bt-audio-sink"))
            .description(if self.bt_applying {
                fl!("bt-audio-sink-applying")
            } else {
                fl!("bt-audio-sink-note")
            })
            .toggler(self.bt_audio_sink, |v| {
                Message::Toggle(Toggle::BluetoothAudioSink, v)
            });

        settings::view_column(vec![
            settings::section()
                .title(fl!("section-bluetooth-audio"))
                .add(item)
                .into(),
        ])
        .into()
    }

    fn about_view(&self) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        let mut transfer = settings::section()
            .title(fl!("section-transfer"))
            .add(
                settings::item::builder(fl!("export"))
                    .description(fl!("export-note", file = PROFILE_FILE))
                    .control(button::standard(fl!("export")).on_press(Message::Export)),
            )
            .add(
                settings::item::builder(fl!("import"))
                    .description(fl!("import-note", file = PROFILE_FILE))
                    .control(button::standard(fl!("import")).on_press(Message::Import)),
            )
            .add(settings::item_row(vec![
                text::caption(fl!("transfer-cli")).into(),
            ]));
        if let Some(notice) = self.notice.as_ref() {
            transfer = transfer.add(settings::item_row(vec![text::body(notice.clone()).into()]));
        }
        settings::view_column(vec![
            text::body(fl!("about-body")).into(),
            transfer.into(),
            settings::section()
                .add(settings::item(fl!("version"), text::body(crate::VERSION)))
                .add(settings::item(fl!("licence"), text::body("GPL-3.0")))
                .into(),
            row::with_capacity(2)
                .spacing(spacing.space_xs)
                .push(button::standard(fl!("report-problem")).on_press(Message::Report))
                .push(button::text(fl!("show-welcome")).on_press(Message::Go(Page::Welcome)))
                .into(),
        ])
        .into()
    }
}

fn percent(v: f64) -> String {
    format!("{} %", (v * 100.0).round() as i64)
}

fn open_writers(
    failure: &mut Option<Failure>,
) -> Option<(Writers, CosmicCompConfig, [u32; 7], CornersConfig, bool)> {
    let comp = match Config::new(COMP_ID, CosmicCompConfig::VERSION) {
        Ok(c) => c,
        Err(err) => {
            error!(?err, "Failed to open the compositor config");
            *failure = Some(Failure::new("ORB-P10", format!("{COMP_ID}: {err}")));
            return None;
        }
    };
    // Missing keys read as defaults, which is what the compositor uses too.
    let config = CosmicCompConfig::get_entry(&comp).unwrap_or_else(|(errs, c)| {
        error!(?errs, "Some compositor settings couldn't be read");
        c
    });

    let mut radii = [corners::DEFAULT_RADIUS; 7];
    let bars = Target::BARS.map(|t| {
        let id = t.bar_config_id().unwrap();
        match Config::new(id, BarCorners::VERSION) {
            Ok(h) => {
                radii[t.index()] = BarCorners::get_entry(&h)
                    .unwrap_or_else(|(_, c)| c)
                    .border_radius;
                Some(h)
            }
            Err(err) => {
                error!(?err, id, "Failed to open bar config");
                failure.get_or_insert(Failure::new("ORB-P14", format!("{id}: {err}")));
                None
            }
        }
    });
    let mut themes = Vec::new();
    for id in THEME_CONFIG_IDS {
        match Config::new(id, ThemeCorners::VERSION) {
            Ok(h) => themes.push((id, h)),
            Err(err) => {
                error!(?err, id, "Failed to open theme config");
                failure.get_or_insert(Failure::new("ORB-P13", format!("{id}: {err}")));
            }
        }
    }
    let active = theme::active().cosmic().corner_radii;
    for t in Target::THEME {
        radii[t.index()] = corners::token(&active, t).unwrap_or(corners::DEFAULT_RADIUS);
    }

    let corners_prefs = Config::new(CORNERS_ID, CornersConfig::VERSION)
        .map_err(|err| error!(?err, "Failed to open Corners settings"))
        .ok();
    let pins = corners_prefs
        .as_ref()
        .map_or_else(CornersConfig::default, |h| {
            CornersConfig::get_entry(h).unwrap_or_else(|(_, c)| c)
        });

    let own = Config::new(APP_ID, 1)
        .map_err(|err| error!(?err, "Failed to open Orbit Settings' own config"))
        .ok();
    let welcomed = own
        .as_ref()
        .and_then(|h| h.get::<bool>(WELCOMED_KEY).ok())
        .unwrap_or(false);

    Some((
        Writers {
            comp,
            own,
            bars,
            themes,
            corners_prefs,
            files: None,
            glass_prefs: Config::new(GLASS_ID, GlassPrefs::VERSION)
                .map_err(|err| error!(?err, "Failed to open the Glass applet's settings"))
                .ok(),
        },
        config,
        radii,
        pins,
        welcomed,
    ))
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    /// The session check, done before the window opens.
    type Flags = Result<(), Failure>;
    type Message = Message;
    const APP_ID: &'static str = APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, session: Self::Flags) -> (Self, app::Task<Self::Message>) {
        let mut nav = nav_bar::Model::default();
        let mut app = Self {
            core,
            nav: nav_bar::Model::default(),
            gate: session.err(),
            writers: None,
            config: CosmicCompConfig::default(),
            radii: [corners::DEFAULT_RADIUS; 7],
            pins: CornersConfig::default(),
            welcomed: false,
            desktop: Default::default(),
            bt_audio_sink: crate::bluetooth::is_audio_sink_enabled(),
            bt_applying: false,
            open_groups: GlassGroup::ALL.to_vec(),
            dragging: false,
            failure: None,
            details_open: false,
            width_options: Vec::new(),
            centering_options: vec![
                fl!("centering-lazy"),
                fl!("centering-always"),
                fl!("centering-on-overflow"),
            ],
            settle_options: vec![
                fl!("settle-stay"),
                fl!("settle-reveal"),
                fl!("settle-center"),
            ],
            position_options: vec![fl!("position-after-focused"), fl!("position-end")],
            shape_options: vec![fl!("bar-pill"), fl!("bar-square")],
            engine_options: vec![fl!("engine-scrolling"), fl!("engine-classic")],
            corner_options: vec![
                fl!("corner-off"),
                fl!("corner-top-left"),
                fl!("corner-top-right"),
                fl!("corner-bottom-left"),
                fl!("corner-bottom-right"),
            ],
            adding: None,
            typed_app: String::new(),
            new_value: 0.5,
            open_apps: Vec::new(),
            animation_options: vec![
                fl!("animation-off"),
                fl!("animation-fade"),
                fl!("animation-pop"),
            ],
            close_options: vec![fl!("close-off"), fl!("close-fade"), fl!("close-pop")],
            history: Vec::new(),
            search: String::new(),
            glass_prefs: GlassPrefs::default(),
            panel_opacity: 0.5,
            wallpaper: Wallpaper::closed(),
            notice: None,
            demo_start: std::time::Instant::now(),
            demo_now: std::time::Instant::now(),
        };

        if app.gate.is_none() {
            let mut failure = None;
            if let Some((writers, config, radii, pins, welcomed)) = open_writers(&mut failure) {
                app.writers = Some(writers);
                app.config = config;
                app.radii = radii;
                app.pins = pins;
                app.welcomed = welcomed;
            }
            if let Some(helper) = app.writers.as_ref().and_then(|w| w.glass_prefs.as_ref()) {
                app.glass_prefs = GlassPrefs::get_entry(helper).unwrap_or_else(|(_, c)| c);
            }
            app.panel_opacity = app
                .glass_prefs
                .opacity
                .or_else(orbit_applet_glass::theme_alpha::current_alpha)
                .unwrap_or(0.5);
            match crate::desktop::open() {
                Ok((helper, desktop)) => {
                    app.desktop = desktop;
                    if let Some(w) = app.writers.as_mut() {
                        w.files = Some(helper);
                    }
                }
                Err(err) => {
                    error!(?err, "Failed to open COSMIC Files' settings");
                    failure.get_or_insert(Failure::new(
                        "ORB-P18",
                        format!("{}: {err}", crate::desktop::FILES_ID),
                    ));
                }
            }
            match Wallpaper::open() {
                Ok(w) => app.wallpaper = w,
                Err(err) => {
                    failure.get_or_insert(err);
                }
            }
            app.failure = failure;
            for page in Page::ALL {
                nav.insert()
                    .text(page.title())
                    .icon(icon::from_name(page.icon()).icon())
                    .data(page);
            }
        }
        app.nav = nav;
        app.rebuild_width_options();
        app.go(if app.welcomed {
            Page::Scrolling
        } else {
            Page::Welcome
        });

        let title = fl!("app-title");
        let task = match app.core.main_window_id() {
            Some(id) => app.set_window_title(title, id),
            None => Task::none(),
        };
        (app, task)
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        // Outside Orbit there is nothing to navigate to.
        self.writers.as_ref().map(|_| &self.nav)
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> app::Task<Self::Message> {
        self.nav.activate(id);
        self.search.clear();
        Task::none()
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        if self.writers.is_none() {
            return Vec::new();
        }
        let undo = button::icon(icon::from_name("edit-undo-symbolic"))
            .on_press_maybe((!self.history.is_empty()).then_some(Message::Undo));
        let undo = widget::tooltip(
            undo,
            text::body(fl!("undo-note")),
            widget::tooltip::Position::Bottom,
        );
        // A narrow header has no room for search next to the page list
        // button, so it sits above the page there.
        if self.core.is_condensed() {
            vec![undo.into()]
        } else {
            vec![self.search_box(Length::Fixed(240.0)), undo.into()]
        }
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        if self.writers.is_none() {
            return Subscription::none();
        }
        let config = self
            .core
            .watch_config::<CosmicCompConfig>(COMP_ID)
            .map(|update| Message::CompChanged(Box::new(update.config)));
        let mut subs = vec![config];
        // The open-app list is only needed while the add form is open.
        if self.adding.is_some() {
            subs.push(open_apps().map(Message::Apps));
        }
        // The service writes its last problem to a file, and orbit-wallpaper
        // can change the settings too. Only watched while the page is open.
        if self.page() == Page::Wallpaper {
            subs.push(
                cosmic::iced::time::every(std::time::Duration::from_secs(1))
                    .map(|_| Message::WallpaperPoll),
            );
        }
        // The welcome picture only moves while it's on screen.
        if self.page() == Page::Welcome && self.search.trim().is_empty() && !self.demo_still() {
            subs.push(
                cosmic::iced::time::every(std::time::Duration::from_millis(33)).map(Message::Tick),
            );
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Self::Message) -> app::Task<Self::Message> {
        // Nothing may change outside an Orbit session.
        if self.writers.is_none() && !matches!(message, Message::ToggleDetails | Message::Report) {
            return Task::none();
        }
        // Undo steps back over the user's own changes: not changes from
        // elsewhere, and a whole slider drag counts as one.
        let records = !matches!(message, Message::CompChanged(_) | Message::Undo);
        let before = records.then(|| self.snapshot());
        let was_dragging = self.dragging;
        let task = self.handle(message);
        if let Some(before) = before
            && before != self.snapshot()
            && !(was_dragging && self.dragging)
        {
            self.history.push(before);
            if self.history.len() > HISTORY_LIMIT {
                self.history.remove(0);
            }
        }
        task
    }

    fn view(&self) -> Element<'_, Self::Message> {
        self.page_view()
    }
}

impl App {
    fn handle(&mut self, message: Message) -> app::Task<Message> {
        match message {
            Message::CompChanged(config) => {
                if !self.dragging {
                    self.config = *config;
                    self.rebuild_width_options();
                }
            }
            Message::Width(i) => {
                if let Some(w) = ScrollingConfig::NEW_COLUMN_WIDTH_PRESETS.get(i) {
                    self.config.scrolling.new_column_width = *w;
                    self.rebuild_width_options();
                    self.save_scrolling();
                }
            }
            Message::Centering(i) => {
                if let Some(c) = CENTERING.get(i) {
                    self.config.scrolling.centering = *c;
                    self.save_scrolling();
                }
            }
            Message::Settle(i) => {
                if let Some(v) = SETTLES.get(i) {
                    self.config.scrolling.scroll_focus_settle = *v;
                    self.save_scrolling();
                }
            }
            Message::Position(i) => {
                if let Some(p) = POSITIONS.get(i) {
                    self.config.scrolling.new_window_position = *p;
                    self.save_scrolling();
                }
            }
            Message::Toggle(which, on) => {
                let s = &mut self.config.scrolling;
                match which {
                    Toggle::CenterLone => s.center_single_column = on,
                    Toggle::FocusFollowsScroll => s.focus_follows_scroll = on,
                    // Same dimmed opacity the Window Layout applet uses.
                    Toggle::Dim => s.offscreen_opacity = if on { 0.6 } else { 1.0 },
                    Toggle::Indicator => s.position_indicator = on,
                    Toggle::SwipeGlide => s.swipe_glide = on,
                    Toggle::FocusFlash => s.focus_flash = on,
                    Toggle::SwipeOverview => s.swipe_overview = on,
                    Toggle::SwipeSnap => s.swipe_snap = on,
                    Toggle::IndicatorTrack => s.indicator_style.track = on,
                    Toggle::BackdropBlur => s.backdrop_blur = on,
                    Toggle::Glass => {
                        self.config.liquid_glass.enabled = on;
                        self.save_glass();
                        if self.glass_prefs.opacity.is_some() {
                            self.sync_panel_opacity();
                        }
                        return Task::none();
                    }
                    Toggle::WallpaperBattery => {
                        self.save_wallpaper(live::PAUSE_ON_BATTERY, on);
                        return Task::none();
                    }
                    Toggle::WallpaperFullscreen => {
                        self.save_wallpaper(live::PAUSE_WHEN_FULLSCREEN, on);
                        return Task::none();
                    }
                    Toggle::RubberBand => s.rubber_band = on,
                    Toggle::GameMode
                    | Toggle::GameGlass
                    | Toggle::GameHotCorner
                    | Toggle::GameGestures
                    | Toggle::BatteryMode
                    | Toggle::BatteryGlass
                    | Toggle::BatteryBlur
                    | Toggle::BatteryAnimations
                    | Toggle::FrameOverlay => {
                        let e = &mut self.config.effects;
                        match which {
                            Toggle::GameMode => e.fullscreen.enabled = on,
                            Toggle::GameGlass => e.fullscreen.glass = on,
                            Toggle::GameHotCorner => e.fullscreen.hot_corner = on,
                            Toggle::GameGestures => e.fullscreen.gestures = on,
                            Toggle::BatteryMode => e.on_battery.enabled = on,
                            Toggle::BatteryGlass => e.on_battery.glass = on,
                            Toggle::BatteryBlur => e.on_battery.backdrop_blur = on,
                            Toggle::BatteryAnimations => e.on_battery.animations = on,
                            _ => e.frame_overlay = on,
                        }
                        self.save_effects();
                        return Task::none();
                    }
                    Toggle::OwnPanelOpacity => {
                        if on {
                            self.glass_prefs.opacity = Some(self.panel_opacity);
                            self.save_glass_prefs();
                            self.sync_panel_opacity();
                        } else {
                            // Hand opacity back to the theme: its own maps go
                            // back, then they're forgotten.
                            self.glass_prefs.opacity = None;
                            self.sync_panel_opacity();
                            self.glass_prefs.saved_dark = None;
                            self.glass_prefs.saved_light = None;
                            self.save_glass_prefs();
                            if let Some(alpha) = orbit_applet_glass::theme_alpha::current_alpha() {
                                self.panel_opacity = alpha;
                            }
                        }
                        return Task::none();
                    }
                    Toggle::BlurTitleBars => {
                        self.config.liquid_glass.force_title_bars = on;
                        self.save_glass();
                        return Task::none();
                    }
                    Toggle::BlurOnlyWithGlass => {
                        self.config.liquid_glass.force_only_with_glass = on;
                        self.save_glass();
                        return Task::none();
                    }
                    Toggle::DesktopIcons | Toggle::DesktopTrash | Toggle::DesktopDrives => {
                        let d = &mut self.desktop;
                        match which {
                            Toggle::DesktopIcons => d.show_content = on,
                            Toggle::DesktopTrash => d.show_trash = on,
                            _ => d.show_mounted_drives = on,
                        }
                        let desktop = self.desktop;
                        if let Some(helper) = self.writers.as_ref().and_then(|w| w.files.as_ref())
                            && let Err(err) = crate::desktop::save(helper, &desktop)
                        {
                            error!(?err, "Failed to write the desktop setting");
                            self.fail(Failure::new(
                                "ORB-P18",
                                format!(
                                    "{}/{}: {err}",
                                    crate::desktop::FILES_ID,
                                    crate::desktop::KEY
                                ),
                            ));
                        }
                        return Task::none();
                    }
                    Toggle::BluetoothAudioSink => {
                        self.bt_audio_sink = on;
                        self.bt_applying = true;
                        return cosmic::task::future(async move {
                            Message::BluetoothApplied(crate::bluetooth::set_audio_sink_enabled(on))
                        });
                    }
                }
                self.save_scrolling();
            }
            Message::Threshold(v) => {
                self.dragging = true;
                self.config.scrolling.focus_scroll_threshold =
                    ((v * 20.0).round() / 20.0).clamp(0.1, 1.0);
                self.save_scrolling();
            }
            Message::BlurStrength(v) => {
                self.dragging = true;
                self.config.scrolling.backdrop_blur_strength = (v.round() as i64).clamp(
                    ScrollingConfig::MIN_BLUR_STRENGTH as i64,
                    ScrollingConfig::MAX_BLUR_STRENGTH as i64,
                ) as u8;
                self.save_scrolling();
            }
            Message::HotCorner(i) => {
                if let Some(corner) = HOT_CORNERS.get(i) {
                    self.config.scrolling.hot_corner = *corner;
                    self.save_scrolling();
                }
            }
            Message::DimAmount(v) => {
                self.dragging = true;
                let dim = ((v * 20.0).round() / 20.0).clamp(0.05, 0.8);
                self.config.scrolling.offscreen_opacity = ((1.0 - dim) * 100.0).round() / 100.0;
                self.save_scrolling();
            }
            Message::Engine(i) => {
                if let Some(engine) = ENGINES.get(i) {
                    self.config.tiling_engine = *engine;
                    self.save_engine();
                }
            }
            Message::IndicatorShape(i) => {
                if let Some(shape) = SHAPES.get(i) {
                    self.config.scrolling.indicator_style.shape = *shape;
                    self.save_scrolling();
                }
            }
            Message::IndicatorHeight(v) => {
                self.dragging = true;
                let (a, b) = IndicatorStyle::HEIGHT_RANGE;
                self.config.scrolling.indicator_style.height =
                    (v.round() as i64).clamp(a as i64, b as i64) as u8;
                self.save_scrolling();
            }
            Message::IndicatorWidth(v) => {
                self.dragging = true;
                let (a, b) = IndicatorStyle::WIDTH_RANGE;
                self.config.scrolling.indicator_style.width =
                    ((v * 20.0).round() / 20.0).clamp(a, b);
                self.save_scrolling();
            }
            Message::IndicatorOffset(v) => {
                self.dragging = true;
                let (a, b) = IndicatorStyle::OFFSET_RANGE;
                self.config.scrolling.indicator_style.offset =
                    (v.round() as i64).clamp(a as i64, b as i64) as u8;
                self.save_scrolling();
            }
            Message::WindowOpacity(v) => {
                self.dragging = true;
                self.config.scrolling.window_opacity =
                    ((v * 100.0).round() / 100.0).clamp(ScrollingConfig::MIN_WINDOW_OPACITY, 1.0);
                self.save_scrolling();
            }
            Message::Glass(knob, v) => {
                self.dragging = true;
                knob.set(&mut self.config.liquid_glass, v);
                self.save_glass();
            }
            Message::Released => self.dragging = false,
            Message::ToggleGroup(group) => {
                if let Some(i) = self.open_groups.iter().position(|g| *g == group) {
                    self.open_groups.remove(i);
                } else {
                    self.open_groups.push(group);
                }
            }
            Message::Corner(target, value) => {
                // Theme writes restyle every open app, so only on release.
                self.radii[target.index()] = value;
            }
            Message::CornerReleased(target) => {
                let value = self.radii[target.index()];
                self.apply_corner(target, value);
            }
            Message::RemoveWidthRule(app_id) => {
                self.config
                    .scrolling
                    .width_rules
                    .retain(|r| r.app_id != app_id);
                self.save_rules();
            }
            Message::RemoveOpacityRule(app_id) => {
                self.config
                    .scrolling
                    .opacity_rules
                    .retain(|r| r.app_id != app_id);
                self.save_rules();
            }
            Message::RemoveBlurRule(app_id) => {
                self.config
                    .liquid_glass
                    .force_rules
                    .retain(|r| r.app_id != app_id);
                self.save_glass();
            }
            Message::StartAdd(kind) => {
                self.adding = Some(kind);
                self.typed_app.clear();
                self.new_value = match kind {
                    RuleKind::Width => self.config.scrolling.new_column_width,
                    RuleKind::Opacity => 0.9,
                    RuleKind::Blur => 0.85,
                };
            }
            Message::CancelAdd => self.adding = None,
            Message::TypedApp(text) => self.typed_app = text,
            Message::PickApp(app_id) => self.typed_app = app_id,
            Message::NewValue(v) => {
                if let Some(kind) = self.adding {
                    let (min, max) = kind.range();
                    self.new_value = ((v * 100.0).round() / 100.0).clamp(min, max);
                }
            }
            Message::ConfirmAdd => {
                let app_id = self.typed_app.trim().to_owned();
                if let (Some(kind), false) = (self.adding, app_id.is_empty()) {
                    let s = &mut self.config.scrolling;
                    // One rule per app: adding again replaces the old value.
                    match kind {
                        RuleKind::Width => {
                            s.width_rules
                                .retain(|r| !r.app_id.eq_ignore_ascii_case(&app_id));
                            s.width_rules.push(WidthRule {
                                app_id,
                                width: self.new_value,
                            });
                        }
                        RuleKind::Opacity => {
                            s.opacity_rules
                                .retain(|r| !r.app_id.eq_ignore_ascii_case(&app_id));
                            s.opacity_rules.push(OpacityRule {
                                app_id,
                                opacity: self.new_value,
                            });
                        }
                        RuleKind::Blur => {
                            let rules = &mut self.config.liquid_glass.force_rules;
                            rules.retain(|r| !r.app_id.eq_ignore_ascii_case(&app_id));
                            rules.push(ForceGlassRule {
                                app_id,
                                opacity: self.new_value,
                            });
                            self.adding = None;
                            self.save_glass();
                            return Task::none();
                        }
                    }
                    self.adding = None;
                    self.save_rules();
                }
            }
            Message::Apps(update) => match update {
                AppsUpdate::Open(ids) => self.open_apps = ids,
                AppsUpdate::Unavailable(err) => {
                    // Typing an ID still works, so this isn't shown as a failure.
                    error!(%err, "Open app list unavailable");
                    self.open_apps.clear();
                }
            },
            Message::FinishWelcome => {
                self.welcomed = true;
                if let Some(own) = self.writers.as_ref().and_then(|w| w.own.as_ref())
                    && let Err(err) = own.set(WELCOMED_KEY, true)
                {
                    error!(?err, "Failed to remember the welcome");
                    self.fail(Failure::new(
                        "ORB-P17",
                        format!("{APP_ID}/{WELCOMED_KEY}: {err}"),
                    ));
                }
                self.go(Page::Scrolling);
            }
            Message::Go(page) => self.go(page),
            Message::ResetScrolling => {
                // Window rules are the user's list, not a look: keep them.
                let keep_widths = std::mem::take(&mut self.config.scrolling.width_rules);
                let keep_opacity = std::mem::take(&mut self.config.scrolling.opacity_rules);
                let blur = self.config.scrolling.backdrop_blur;
                let strength = self.config.scrolling.backdrop_blur_strength;
                let opacity = self.config.scrolling.window_opacity;
                self.config.scrolling = ScrollingConfig {
                    width_rules: keep_widths,
                    opacity_rules: keep_opacity,
                    backdrop_blur: blur,
                    backdrop_blur_strength: strength,
                    window_opacity: opacity,
                    ..ScrollingConfig::default()
                };
                self.rebuild_width_options();
                self.save_scrolling();
            }
            Message::ResetGlass => {
                let d = ScrollingConfig::default();
                let s = &mut self.config.scrolling;
                s.backdrop_blur = d.backdrop_blur;
                s.backdrop_blur_strength = d.backdrop_blur_strength;
                s.window_opacity = d.window_opacity;
                self.save_scrolling();
                // Keep whether glass is on and its per-app rules.
                let g = &self.config.liquid_glass;
                self.config.liquid_glass = LiquidGlassConfig {
                    enabled: g.enabled,
                    force_rules: g.force_rules.clone(),
                    ..LiquidGlassConfig::default()
                };
                self.save_glass();
            }
            Message::ToggleDetails => self.details_open = !self.details_open,
            Message::Report => {
                let failure = self
                    .gate
                    .clone()
                    .or_else(|| self.failure.clone())
                    .or_else(|| self.wallpaper_failure())
                    .unwrap_or_else(|| Failure::new("ORB-P00", "report requested by the user"));
                if let Err(err) = std::process::Command::new("xdg-open")
                    .arg(failure.report_url())
                    .spawn()
                {
                    error!(?err, "Failed to open the browser");
                }
            }
            Message::Dismiss => self.failure = None,
            Message::BluetoothApplied(res) => {
                self.bt_applying = false;
                if let Err(err) = res {
                    error!(?err, "Failed to update Bluetooth audio sink setting");
                    self.bt_audio_sink = crate::bluetooth::is_audio_sink_enabled();
                    self.fail(Failure::new("ORB-P19", err));
                }
            }
            Message::AnimationSpeed(v) => {
                self.dragging = true;
                let (a, b) = EffectsConfig::ANIMATION_SPEED_RANGE;
                self.config.effects.animation_speed = ((v * 10.0).round() / 10.0).clamp(a, b);
                self.save_effects();
            }
            Message::WindowAnimation(i) => {
                if let Some(a) = ANIMATIONS.get(i) {
                    self.config.effects.window_animation = *a;
                    self.save_effects();
                }
            }
            Message::CloseAnimation(i) => {
                if let Some(a) = ANIMATIONS.get(i) {
                    self.config.effects.close_animation = *a;
                    self.save_effects();
                }
            }
            Message::ResetEffects => {
                self.config.effects = EffectsConfig::default();
                self.config.scrolling.rubber_band = ScrollingConfig::default().rubber_band;
                self.save_effects();
                self.save_scrolling();
            }
            Message::Preset(preset) => {
                let mut config = self.config.clone();
                preset.apply(&mut config);
                let p = profile::Profile {
                    tiling_engine: None,
                    scrolling: Some(config.scrolling),
                    liquid_glass: Some(config.liquid_glass),
                    effects: Some(config.effects),
                };
                self.restore(p);
            }
            Message::Undo => {
                if let Some(previous) = self.history.pop() {
                    self.dragging = false;
                    self.restore(previous);
                }
            }
            Message::Search(text) => self.search = text,
            Message::Tick(now) => self.demo_now = now,
            Message::PanelOpacity(v) => {
                // Rebuilding the theme restyles every app, so only on release.
                self.panel_opacity = ((v * 100.0).round() / 100.0)
                    .clamp(PANEL_OPACITY_RANGE.0, PANEL_OPACITY_RANGE.1);
            }
            Message::PanelOpacityReleased => {
                if self.glass_prefs.opacity != Some(self.panel_opacity) {
                    self.glass_prefs.opacity = Some(self.panel_opacity);
                    self.save_glass_prefs();
                    self.sync_panel_opacity();
                }
            }
            Message::WallpaperPoll => {
                if !self.dragging {
                    self.wallpaper.refresh();
                }
            }
            Message::WallpaperSource(i) => {
                let source = self.wallpaper.source_at(i);
                self.save_wallpaper(live::SOURCE, source);
            }
            Message::WallpaperChoose(video) => {
                return cosmic::task::future(async move {
                    Message::WallpaperChosen(wallpaper::choose(video).await)
                });
            }
            Message::WallpaperChosen(Ok(None)) => {}
            Message::WallpaperChosen(Ok(source)) => self.save_wallpaper(live::SOURCE, source),
            Message::WallpaperChosen(Err(detail)) => {
                error!(detail, "The file picker failed");
                self.fail(Failure::new("ORB-P27", detail));
            }
            Message::WallpaperFps(v) => {
                self.dragging = true;
                self.wallpaper.live.fps = v.round().clamp(1.0, 144.0) as u32;
            }
            Message::WallpaperScale(v) => {
                self.dragging = true;
                // Tidy numbers in the file: 0.55, not 0.5500000119.
                self.wallpaper.live.render_scale = ((v * 100.0).round() / 100.0) as f32;
            }
            Message::WallpaperReleased => {
                self.dragging = false;
                let (fps, scale) = (self.wallpaper.live.fps, self.wallpaper.live.render_scale);
                self.save_wallpaper(live::FPS, fps);
                self.save_wallpaper(live::RENDER_SCALE, scale);
            }
            Message::Export => {
                self.notice = None;
                let Some(path) = Self::profile_path() else {
                    self.fail(Failure::new("ORB-P23", "HOME is not set"));
                    return Task::none();
                };
                let result = profile::to_text(&self.snapshot()).and_then(|text| {
                    std::fs::write(&path, format!("{text}\n")).map_err(|e| {
                        profile::ProfileError::WriteFile(format!("{}: {e}", path.display()))
                    })
                });
                match result {
                    Ok(()) => {
                        self.notice = Some(fl!(
                            "export-done",
                            file = crate::failure::redact(&path.display().to_string())
                        ))
                    }
                    Err(e) => self.fail(Failure::new(e.code(), e.detail())),
                }
            }
            Message::Import => {
                self.notice = None;
                let Some(path) = Self::profile_path() else {
                    self.fail(Failure::new("ORB-P22", "HOME is not set"));
                    return Task::none();
                };
                let parsed = std::fs::read_to_string(&path)
                    .map_err(|e| profile::ProfileError::BadFile(format!("{}: {e}", path.display())))
                    .and_then(|text| profile::parse(&text));
                match parsed {
                    Ok(p) => {
                        self.restore(p);
                        self.notice = Some(fl!(
                            "import-done",
                            file = crate::failure::redact(&path.display().to_string())
                        ));
                    }
                    Err(e) => self.fail(Failure::new(e.code(), e.detail())),
                }
            }
        }
        Task::none()
    }

    fn page_view(&self) -> Element<'_, Message> {
        if let Some(gate) = self.gate.as_ref() {
            return self.gate_view(gate);
        }
        if self.writers.is_none()
            && let Some(f) = self.failure.as_ref()
        {
            return self.gate_view(f);
        }
        let spacing = theme::active().cosmic().spacing;
        let searching = !self.search.trim().is_empty();
        let page = match self.page() {
            _ if searching => self.search_view(),
            Page::Welcome => self.welcome_view(),
            Page::Scrolling => self.scrolling_view(),
            Page::Appearance => self.appearance_view(),
            Page::Wallpaper => self.wallpaper_view(),
            Page::Effects => self.effects_view(),
            Page::Corners => self.corners_view(),
            Page::Rules => self.rules_view(),
            Page::Shortcuts => self.shortcuts_view(),
            Page::Bluetooth => self.bluetooth_view(),
            Page::About => self.about_view(),
        };
        let mut content = column::with_capacity(3).spacing(spacing.space_m);
        if self.core.is_condensed() {
            content = content.push(self.search_box(Length::Fill));
        }
        if searching {
            content = content.push(text::title3(fl!("search-results")));
        } else if self.page() != Page::Welcome {
            content = content.push(text::title3(self.page().title()));
        }
        if let Some(f) = self.failure.as_ref() {
            content = content.push(
                container(self.failure_view(f, true))
                    .padding(spacing.space_s)
                    .width(Length::Fill)
                    .class(theme::Container::Card),
            );
        }
        content = content.push(page);
        widget::scrollable(
            container(content.max_width(800))
                .center_x(Length::Fill)
                .padding([spacing.space_m, spacing.space_l]),
        )
        .height(Length::Fill)
        .into()
    }
}
