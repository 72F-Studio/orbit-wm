// SPDX-License-Identifier: GPL-3.0-only
use cosmic::ApplicationExt;

use crate::{
    failure::Failure,
    fl,
    pages::{self, Knob, Page},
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
    CenteringPolicy, CosmicCompConfig, LiquidGlassConfig, NewWindowPosition, ScrollingConfig,
};
use orbit_applet_corners::config::{
    self as corners, APPLET_CONFIG_ID as CORNERS_ID, BarCorners, CornersConfig, THEME_CONFIG_IDS,
    Target, ThemeCorners,
};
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
const POSITIONS: [NewWindowPosition; 2] = [NewWindowPosition::AfterFocused, NewWindowPosition::End];

/// Everything the app writes to. Only opened inside an Orbit session.
struct Writers {
    comp: Config,
    own: Option<Config>,
    bars: [Option<Config>; 2],
    themes: Vec<(&'static str, Config)>,
    corners_prefs: Option<Config>,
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
    glass_more: bool,
    /// Set while a slider is held, so our own writes echoing back through the
    /// watcher don't pull the handle back.
    dragging: bool,
    failure: Option<Failure>,
    details_open: bool,
    width_options: Vec<String>,
    centering_options: Vec<String>,
    position_options: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum Toggle {
    CenterLone,
    FocusFollowsScroll,
    Dim,
    Indicator,
    BackdropBlur,
    Glass,
}

#[derive(Clone, Debug)]
pub enum Message {
    CompChanged(Box<CosmicCompConfig>),
    Width(usize),
    Centering(usize),
    Position(usize),
    Toggle(Toggle, bool),
    Threshold(f64),
    BlurStrength(f64),
    WindowOpacity(f64),
    Glass(Knob, f64),
    /// A scrolling or glass slider was let go.
    Released,
    GlassMore,
    Corner(Target, u32),
    CornerReleased(Target),
    RemoveWidthRule(String),
    RemoveOpacityRule(String),
    FinishWelcome,
    Go(Page),
    ResetScrolling,
    ResetGlass,
    ToggleDetails,
    Report,
    Dismiss,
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
        let layout = settings::section()
            .title(fl!("section-layout"))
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
            .add(
                settings::item::builder(fl!("position-indicator"))
                    .description(fl!("position-indicator-note"))
                    .toggler(s.position_indicator, |v| {
                        Message::Toggle(Toggle::Indicator, v)
                    }),
            );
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
        }
        settings::view_column(vec![
            layout.into(),
            new_windows.into(),
            focus.into(),
            row::with_capacity(1)
                .push(button::standard(fl!("reset-scrolling")).on_press(Message::ResetScrolling))
                .into(),
        ])
        .into()
    }

    fn appearance_view(&self) -> Element<'_, Message> {
        let s = &self.config.scrolling;
        let g = &self.config.liquid_glass;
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
            let knobs: Vec<Knob> = if self.glass_more {
                Knob::MAIN.into_iter().chain(Knob::MORE).collect()
            } else {
                Knob::MAIN.to_vec()
            };
            for knob in knobs {
                let value = knob.get(g);
                glass = glass.add(Self::slider_item(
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
            let (label, chevron) = if self.glass_more {
                (fl!("fewer-controls"), "go-up-symbolic")
            } else {
                (fl!("more-controls"), "go-down-symbolic")
            };
            glass = glass.add(
                button::text(label)
                    .trailing_icon(icon::from_name(chevron).size(16))
                    .on_press(Message::GlassMore),
            );
        }
        settings::view_column(vec![
            blur.into(),
            glass.into(),
            text::caption(fl!("glass-elsewhere")).into(),
            row::with_capacity(1)
                .push(button::standard(fl!("reset-glass")).on_press(Message::ResetGlass))
                .into(),
        ])
        .into()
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

    fn rules_view(&self) -> Element<'_, Message> {
        let s = &self.config.scrolling;
        let mut widths = settings::section().title(fl!("section-width-rules"));
        if s.width_rules.is_empty() {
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
        let mut opacity = settings::section().title(fl!("section-opacity-rules"));
        if s.opacity_rules.is_empty() {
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

    fn about_view(&self) -> Element<'_, Message> {
        let spacing = theme::active().cosmic().spacing;
        settings::view_column(vec![
            text::body(fl!("about-body")).into(),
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
            glass_more: false,
            dragging: false,
            failure: None,
            details_open: false,
            width_options: Vec::new(),
            centering_options: vec![
                fl!("centering-lazy"),
                fl!("centering-always"),
                fl!("centering-on-overflow"),
            ],
            position_options: vec![fl!("position-after-focused"), fl!("position-end")],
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
        Task::none()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        if self.writers.is_none() {
            return Subscription::none();
        }
        self.core
            .watch_config::<CosmicCompConfig>(COMP_ID)
            .map(|update| Message::CompChanged(Box::new(update.config)))
    }

    fn update(&mut self, message: Self::Message) -> app::Task<Self::Message> {
        // Nothing may change outside an Orbit session.
        if self.writers.is_none() && !matches!(message, Message::ToggleDetails | Message::Report) {
            return Task::none();
        }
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
                    Toggle::BackdropBlur => s.backdrop_blur = on,
                    Toggle::Glass => {
                        self.config.liquid_glass.enabled = on;
                        self.save_glass();
                        return Task::none();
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
            Message::GlassMore => self.glass_more = !self.glass_more,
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
                    .unwrap_or_else(|| Failure::new("ORB-P00", "report requested by the user"));
                if let Err(err) = std::process::Command::new("xdg-open")
                    .arg(failure.report_url())
                    .spawn()
                {
                    error!(?err, "Failed to open the browser");
                }
            }
            Message::Dismiss => self.failure = None,
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        if let Some(gate) = self.gate.as_ref() {
            return self.gate_view(gate);
        }
        if self.writers.is_none()
            && let Some(f) = self.failure.as_ref()
        {
            return self.gate_view(f);
        }
        let spacing = theme::active().cosmic().spacing;
        let page = match self.page() {
            Page::Welcome => self.welcome_view(),
            Page::Scrolling => self.scrolling_view(),
            Page::Appearance => self.appearance_view(),
            Page::Corners => self.corners_view(),
            Page::Rules => self.rules_view(),
            Page::Shortcuts => self.shortcuts_view(),
            Page::About => self.about_view(),
        };
        let mut content = column::with_capacity(3).spacing(spacing.space_m);
        if self.page() != Page::Welcome {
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
