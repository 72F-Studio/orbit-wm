// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    apps::{AppsUpdate, open_apps},
    config::{
        ALL_WINDOWS, APPLET_CONFIG_ID, BuilderAlpha, COMP_CONFIG_ID, CompGlass,
        FORCE_DEFAULT_OPACITY, FORCE_OPACITY_RANGE, ForceGlassRule, GlassPrefs, KEY, Knob,
        LiquidGlass, Section, snap_force_opacity,
    },
    fl, theme_alpha,
};
use cosmic::{
    Element, Task,
    app::{self, Core},
    applet::{menu_button, padded_control},
    cosmic_config::{Config, ConfigGet, ConfigSet, CosmicConfigEntry},
    cosmic_theme::{DARK_THEME_BUILDER_ID, LIGHT_THEME_BUILDER_ID, Spacing},
    iced::widget::{column, row},
    iced::{
        Alignment, Length, Limits, Subscription,
        platform_specific::shell::wayland::commands::popup::destroy_popup, window::Id,
    },
    theme,
    widget::{button, container, divider, icon, scrollable, slider, text, text_input, toggler},
};
use tracing::error;

const ID: &str = "com.studio72f.OrbitGlass";
const ICON: &str = "com.studio72f.OrbitGlass-symbolic";
const ISSUES_URL: &str = "https://github.com/72F-Studio/orbit-comp/issues/new";

const POPUP_WIDTH: f32 = 380.0;
const POPUP_MAX_HEIGHT: f32 = 720.0;
/// Room kept below the scroll area for the pinned footer and padding.
const POPUP_FOOTER_RESERVE: f32 = 72.0;

/// A user-visible failure. Each stage has its own stable code.
#[derive(Clone, Debug)]
struct Failure {
    code: &'static str,
    detail: String,
}

impl Failure {
    fn new(code: &'static str, detail: impl std::fmt::Display) -> Self {
        Self {
            code,
            detail: redact(&detail.to_string()),
        }
    }

    fn texts(&self) -> (String, String, String) {
        match self.code {
            "ORB-G01" => (fl!("g01-headline"), fl!("g01-description"), fl!("g01-why")),
            "ORB-G02" => (fl!("g02-headline"), fl!("g02-description"), fl!("g02-why")),
            "ORB-G03" => (fl!("g03-headline"), fl!("g03-description"), fl!("g03-why")),
            "ORB-G04" => (fl!("g04-headline"), fl!("g04-description"), fl!("g04-why")),
            "ORB-G05" => (fl!("g05-headline"), fl!("g05-description"), fl!("g05-why")),
            _ => (fl!("g06-headline"), fl!("g06-description"), fl!("g06-why")),
        }
    }
}

/// Keep the home folder (and with it the user name) out of anything shown
/// or reported.
fn redact(s: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() => s.replace(&home, "~"),
        _ => s.to_owned(),
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub struct Glass {
    core: Core,
    popup: Option<Id>,
    /// What the config holds now (or, mid-drag, what the sliders show).
    glass: LiquidGlass,
    helper: Option<Config>,
    prefs: GlassPrefs,
    prefs_helper: Option<Config>,
    /// The opacity slider's position. Written to the theme on release only,
    /// since every theme write restyles every open app.
    opacity: f64,
    /// Set while a slider is held, so our own writes echoing back through the
    /// watcher don't pull the handle back to an older value.
    dragging: bool,
    open_sections: Vec<Section>,
    /// App IDs of open windows, for adding force rules with a click.
    open_apps: Vec<String>,
    /// The open-app list couldn't be read; typing an ID still works.
    apps_unavailable: bool,
    typed_app: String,
    failure: Option<Failure>,
    details_open: bool,
}

#[derive(Clone, Debug)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    Update(LiquidGlass),
    /// A theme Builder's alpha map changed, perhaps from Settings.
    BuilderChanged,
    Enable(bool),
    /// Written on every step, so the glass changes live under the slider.
    /// Opacity only moves the handle until release.
    Drag(Knob, f64),
    Release(Knob),
    OwnOpacity(bool),
    ToggleSection(Section),
    Apps(AppsUpdate),
    AllWindows(bool),
    AddRule(String),
    RemoveRule(String),
    /// Written on every step, like the glass sliders.
    RuleOpacity(String, f64),
    RuleReleased,
    TitleBars(bool),
    OnlyWithGlass(bool),
    TypedApp(String),
    AddTyped,
    Reset,
    ToggleDetails,
    Report,
    Dismiss,
}

impl Glass {
    fn write(&mut self) {
        let Some(helper) = self.helper.as_ref() else {
            return;
        };
        if let Err(err) = helper.set(KEY, &self.glass) {
            error!(?err, "Failed to write liquid_glass");
            self.fail(Failure::new("ORB-G03", format!("{COMP_CONFIG_ID}/{KEY}: {err}")));
        }
    }

    fn save_prefs(&mut self) {
        let Some(helper) = self.prefs_helper.as_ref() else {
            return;
        };
        if let Err(err) = self.prefs.write_entry(helper) {
            error!(?err, "Failed to save the applet's settings");
            self.fail(Failure::new("ORB-G06", format!("{APPLET_CONFIG_ID}: {err}")));
        }
    }

    /// Put the theme's opacity where the settings say: the pinned value while
    /// glass is on, the saved original otherwise.
    fn sync_opacity(&mut self) {
        let result = match (self.glass.enabled, self.prefs.opacity) {
            (true, Some(alpha)) => {
                if self.prefs.saved_dark.is_none() && self.prefs.saved_light.is_none() {
                    let (dark, light) = theme_alpha::current_maps();
                    self.prefs.saved_dark = dark;
                    self.prefs.saved_light = light;
                    self.save_prefs();
                }
                let map = theme_alpha::uniform(alpha);
                theme_alpha::apply(Some(map), Some(map))
            }
            _ => theme_alpha::apply(self.prefs.saved_dark, self.prefs.saved_light),
        };
        if let Err(e) = result {
            self.fail(Failure::new(e.code, e.detail));
        }
    }

    fn fail(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.details_open = false;
    }

    fn title(knob: Knob) -> String {
        match knob {
            Knob::Bezel => fl!("bezel"),
            Knob::Refraction => fl!("refraction"),
            Knob::Falloff => fl!("falloff"),
            Knob::Chromatic => fl!("chromatic"),
            Knob::Rim => fl!("rim"),
            Knob::StrokeWidth => fl!("stroke-width"),
            Knob::LightAngle => fl!("light-angle"),
            Knob::Sheen => fl!("sheen"),
            Knob::Glint => fl!("glint"),
            Knob::Blur => fl!("blur"),
            Knob::Opacity => fl!("opacity"),
            Knob::Saturation => fl!("saturation"),
            Knob::Brightness => fl!("brightness"),
            Knob::Contrast => fl!("contrast"),
            Knob::Grain => fl!("grain"),
        }
    }

    fn note(knob: Knob) -> String {
        match knob {
            Knob::Bezel => fl!("bezel-note"),
            Knob::Refraction => fl!("refraction-note"),
            Knob::Falloff => fl!("falloff-note"),
            Knob::Chromatic => fl!("chromatic-note"),
            Knob::Rim => fl!("rim-note"),
            Knob::StrokeWidth => fl!("stroke-width-note"),
            Knob::LightAngle => fl!("light-angle-note"),
            Knob::Sheen => fl!("sheen-note"),
            Knob::Glint => fl!("glint-note"),
            Knob::Blur => fl!("blur-note"),
            Knob::Opacity => fl!("opacity-note"),
            Knob::Saturation => fl!("saturation-note"),
            Knob::Brightness => fl!("brightness-note"),
            Knob::Contrast => fl!("contrast-note"),
            Knob::Grain => fl!("grain-note"),
        }
    }

    fn section_title(section: Section) -> String {
        match section {
            Section::Shape => fl!("section-shape"),
            Section::Light => fl!("section-light"),
            Section::Material => fl!("section-material"),
            Section::Windows => fl!("section-windows"),
        }
    }

    fn value(&self, knob: Knob) -> f64 {
        knob.get(&self.glass).unwrap_or(self.opacity)
    }

    fn row_for(&self, knob: Knob) -> Element<'_, Message> {
        let space_xxxs = theme::active().cosmic().spacing.space_xxxs;
        let (min, max) = knob.range();
        let value = self.value(knob);

        if knob == Knob::Opacity {
            let own = self.prefs.opacity.is_some();
            let header = row!(
                column![
                    text::body(Self::title(knob)),
                    text::caption(if own {
                        fl!("opacity-note")
                    } else {
                        fl!("opacity-theme", value = knob.display(value))
                    }),
                ]
                .width(Length::Fill),
                toggler(own).on_toggle(Message::OwnOpacity),
            )
            .spacing(12)
            .align_y(Alignment::Center);
            if !own {
                return padded_control(header).into();
            }
            let bar = slider(min..=max, value, move |v| Message::Drag(knob, v))
                .step(knob.step())
                .on_release(Message::Release(knob))
                .width(Length::Fill);
            return padded_control(
                column![
                    header,
                    row!(bar, text::body(knob.display(value)))
                        .spacing(12)
                        .align_y(Alignment::Center),
                ]
                .spacing(space_xxxs),
            )
            .into();
        }

        let header = row!(
            column![text::body(Self::title(knob)), text::caption(Self::note(knob))]
                .width(Length::Fill),
            text::body(knob.display(value)),
        )
        .spacing(12)
        .align_y(Alignment::Center);

        let bar = slider(min..=max, value, move |v| Message::Drag(knob, v))
            .step(knob.step())
            .on_release(Message::Release(knob))
            .width(Length::Fill);

        padded_control(column![header, bar].spacing(space_xxxs)).into()
    }

    /// One collapsible group: a heading row toggles it.
    fn section(&self, section: Section) -> Element<'_, Message> {
        let open = self.open_sections.contains(&section);
        let chevron = if open {
            "go-up-symbolic"
        } else {
            "go-down-symbolic"
        };
        let header = menu_button(
            row!(
                text::heading(Self::section_title(section)).width(Length::Fill),
                icon::from_name(chevron).size(16).icon(),
            )
            .align_y(Alignment::Center),
        )
        .on_press(Message::ToggleSection(section));
        if !open {
            return header.into();
        }
        let mut body = column![header];
        if section == Section::Windows {
            return body.push(self.windows_body()).into();
        }
        for &knob in section.knobs() {
            body = body.push(self.row_for(knob));
        }
        body.into()
    }

    fn rule(&self, app_id: &str) -> Option<&ForceGlassRule> {
        self.glass.force_rules.iter().find(|r| r.app_id == app_id)
    }

    /// One app's rule: its name, an opacity slider and a remove button.
    fn rule_row(&self, rule: &ForceGlassRule) -> Element<'_, Message> {
        let space_xxxs = theme::active().cosmic().spacing.space_xxxs;
        let (min, max) = FORCE_OPACITY_RANGE;
        let id = rule.app_id.clone();
        let remove_id = rule.app_id.clone();
        padded_control(
            column![
                row!(
                    text::body(rule.app_id.clone()).width(Length::Fill),
                    text::body(format!("{} %", (rule.opacity * 100.0).round() as i64)),
                    button::text(fl!("remove")).on_press(Message::RemoveRule(remove_id)),
                )
                .spacing(12)
                .align_y(Alignment::Center),
                slider(min..=max, rule.opacity, move |v| Message::RuleOpacity(id.clone(), v))
                    .step(0.01)
                    .on_release(Message::RuleReleased)
                    .width(Length::Fill),
            ]
            .spacing(space_xxxs),
        )
        .into()
    }

    fn windows_body(&self) -> Element<'_, Message> {
        let space_xxxs = theme::active().cosmic().spacing.space_xxxs;
        let mut body = column![padded_control(text::caption(fl!("windows-note")))];

        // Every window.
        let all = self.rule(ALL_WINDOWS);
        body = body.push(padded_control(
            row!(
                column![
                    text::body(fl!("all-windows")),
                    text::caption(fl!("all-windows-note")),
                ]
                .width(Length::Fill),
                toggler(all.is_some()).on_toggle(Message::AllWindows),
            )
            .spacing(12)
            .align_y(Alignment::Center),
        ));
        if let Some(all) = all {
            let (min, max) = FORCE_OPACITY_RANGE;
            body = body.push(padded_control(
                row!(
                    slider(min..=max, all.opacity, |v| Message::RuleOpacity(
                        ALL_WINDOWS.to_string(),
                        v
                    ))
                    .step(0.01)
                    .on_release(Message::RuleReleased)
                    .width(Length::Fill),
                    text::body(format!("{} %", (all.opacity * 100.0).round() as i64)),
                )
                .spacing(12)
                .align_y(Alignment::Center),
            ));
        }

        // How rules apply.
        for (title, note, on, message) in [
            (
                fl!("title-bars"),
                fl!("title-bars-note"),
                self.glass.force_title_bars,
                Message::TitleBars as fn(bool) -> Message,
            ),
            (
                fl!("only-with-glass"),
                fl!("only-with-glass-note"),
                self.glass.force_only_with_glass,
                Message::OnlyWithGlass as fn(bool) -> Message,
            ),
        ] {
            body = body.push(padded_control(
                row!(
                    column![text::body(title), text::caption(note)].width(Length::Fill),
                    toggler(on).on_toggle(message),
                )
                .spacing(12)
                .align_y(Alignment::Center),
            ));
        }

        // One app at a time.
        for rule in self.glass.force_rules.iter().filter(|r| r.app_id != ALL_WINDOWS) {
            body = body.push(self.rule_row(rule));
        }

        let addable: Vec<&String> = self
            .open_apps
            .iter()
            .filter(|id| {
                !self
                    .glass
                    .force_rules
                    .iter()
                    .any(|r| r.app_id.eq_ignore_ascii_case(id))
            })
            .collect();
        if !addable.is_empty() {
            body = body.push(padded_control(text::caption(fl!("add-open-app"))));
            for id in addable {
                body = body.push(
                    menu_button(
                        row!(
                            icon::from_name("list-add-symbolic").size(16).icon(),
                            text::body(id.clone()),
                        )
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::AddRule(id.clone())),
                );
            }
        } else if self.apps_unavailable {
            body = body.push(padded_control(text::caption(fl!("open-apps-unavailable"))));
        }
        body = body.push(padded_control(
            column![
                text::caption(fl!("add-by-id")),
                row!(
                    text_input(fl!("app-id-placeholder"), &self.typed_app)
                        .on_input(Message::TypedApp)
                        .on_submit(|_| Message::AddTyped)
                        .width(Length::Fill),
                    button::standard(fl!("add")).on_press(Message::AddTyped),
                )
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(space_xxxs),
        ));
        body.into()
    }

    fn add_rule(&mut self, app_id: String) {
        let app_id = app_id.trim().to_string();
        if app_id.is_empty()
            || self
                .glass
                .force_rules
                .iter()
                .any(|r| r.app_id.eq_ignore_ascii_case(&app_id))
        {
            return;
        }
        self.glass.force_rules.push(ForceGlassRule {
            app_id,
            opacity: FORCE_DEFAULT_OPACITY,
        });
        self.write();
    }

    fn failure_section(&self, space_xxxs: u16) -> Option<Element<'_, Message>> {
        let failure = self.failure.as_ref()?;
        let (headline, description, why) = failure.texts();
        let (chevron, toggle_label) = if self.details_open {
            ("go-up-symbolic", fl!("view-less"))
        } else {
            ("go-down-symbolic", fl!("view-more"))
        };
        let mut section = column![
            padded_control(
                column![text::heading(headline), text::caption(description)].spacing(space_xxxs)
            ),
            menu_button(row!(
                text::body(toggle_label).width(Length::Fill),
                icon::from_name(chevron).size(16).icon(),
            ))
            .on_press(Message::ToggleDetails),
        ];
        if self.details_open {
            section = section.push(padded_control(
                column![
                    text::caption(why),
                    text::caption(fl!("error-code", code = failure.code)),
                    text::caption(failure.detail.clone()),
                ]
                .spacing(space_xxxs),
            ));
        }
        section = section.push(padded_control(
            column![
                row!(
                    button::standard(fl!("report")).on_press(Message::Report),
                    button::text(fl!("dismiss")).on_press(Message::Dismiss),
                )
                .spacing(8)
                .align_y(Alignment::Center),
                text::caption(fl!("report-note")),
            ]
            .spacing(space_xxxs),
        ));
        Some(section.into())
    }
}

impl cosmic::Application for Glass {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, app::Task<Self::Message>) {
        let mut failure = None;
        let helper = match Config::new(COMP_CONFIG_ID, CompGlass::VERSION) {
            Ok(h) => Some(h),
            Err(err) => {
                error!(?err, "Failed to open the compositor's settings");
                failure = Some(Failure::new("ORB-G01", format!("{COMP_CONFIG_ID}: {err}")));
                None
            }
        };
        let glass = match helper.as_ref().map(|h| h.get::<LiquidGlass>(KEY)) {
            Some(Ok(glass)) => glass,
            // A key that was never written isn't a failure: glass starts off.
            Some(Err(err)) if err.is_err() => {
                error!(?err, "Failed to read liquid_glass");
                failure.get_or_insert(Failure::new("ORB-G02", format!("{COMP_CONFIG_ID}/{KEY}: {err}")));
                LiquidGlass::default()
            }
            _ => LiquidGlass::default(),
        };

        let prefs_helper = match Config::new(APPLET_CONFIG_ID, GlassPrefs::VERSION) {
            Ok(h) => Some(h),
            Err(err) => {
                error!(?err, "Failed to open the applet's settings");
                failure.get_or_insert(Failure::new("ORB-G06", format!("{APPLET_CONFIG_ID}: {err}")));
                None
            }
        };
        // A first run has no saved settings yet; that's not a failure.
        let prefs = prefs_helper.as_ref().map_or_else(GlassPrefs::default, |h| {
            GlassPrefs::get_entry(h).unwrap_or_else(|(_, c)| c)
        });
        let open_sections = if prefs.open_sections.is_empty() {
            vec![Section::Shape]
        } else {
            prefs
                .open_sections
                .iter()
                .filter_map(|k| Section::from_key(k))
                .collect()
        };
        let opacity = prefs
            .opacity
            .or_else(theme_alpha::current_alpha)
            .map_or(0.5, |a| Knob::Opacity.snap(a));

        let mut app = Self {
            core,
            popup: None,
            glass,
            helper,
            prefs,
            prefs_helper,
            opacity,
            dragging: false,
            open_sections,
            open_apps: Vec::new(),
            apps_unavailable: false,
            typed_app: String::new(),
            failure,
            details_open: false,
        };
        // Put the pinned opacity back in case Settings rebuilt the theme while
        // logged out.
        if app.glass.enabled && app.prefs.opacity.is_some() {
            app.sync_opacity();
        }
        (app, Task::none())
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        Subscription::batch([
            self.core
                .watch_config::<CompGlass>(COMP_CONFIG_ID)
                .map(|u| Message::Update(u.config.liquid_glass)),
            self.core
                .watch_config::<BuilderAlpha>(DARK_THEME_BUILDER_ID)
                .map(|_| Message::BuilderChanged),
            self.core
                .watch_config::<BuilderAlpha>(LIGHT_THEME_BUILDER_ID)
                .map(|_| Message::BuilderChanged),
            open_apps().map(Message::Apps),
        ])
    }

    fn update(&mut self, message: Self::Message) -> app::Task<Self::Message> {
        match message {
            Message::TogglePopup => {
                return if let Some(p) = self.popup.take() {
                    destroy_popup(p)
                } else {
                    cosmic::surface::surface_task(cosmic::surface::action::app_popup(
                        |_| Default::default(),
                        |app: &mut Self| {
                            let new_id = Id::unique();
                            app.popup = Some(new_id);
                            let mut settings = app.core.applet.get_popup_settings(
                                app.core.main_window_id().unwrap(),
                                new_id,
                                None,
                                None,
                                None,
                            );
                            settings.positioner.size_limits = popup_limits();
                            settings
                        },
                        None,
                    ))
                };
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                }
                self.dragging = false;
            }
            Message::Update(glass) => {
                if !self.dragging {
                    let was_enabled = self.glass.enabled;
                    let enabled = glass.enabled;
                    self.glass = glass;
                    // Glass switched elsewhere (a hand edit): follow it.
                    if was_enabled != enabled && self.prefs.opacity.is_some() {
                        self.sync_opacity();
                    }
                }
            }
            Message::BuilderChanged => {
                // Settings rebuilds the Builder on appearance changes. Keep the
                // pinned opacity while glass is on. `apply` skips a theme that
                // already matches, so our own writes don't loop.
                if self.glass.enabled && self.prefs.opacity.is_some() && !self.dragging {
                    self.sync_opacity();
                }
            }
            Message::Enable(on) => {
                self.glass.enabled = on;
                self.write();
                self.sync_opacity();
            }
            Message::Drag(knob, value) => {
                self.dragging = true;
                if knob == Knob::Opacity {
                    self.opacity = knob.snap(value);
                } else {
                    let before = self.glass.clone();
                    knob.set(&mut self.glass, value);
                    if self.glass != before {
                        self.write();
                    }
                }
            }
            Message::Release(knob) => {
                self.dragging = false;
                if knob == Knob::Opacity {
                    if self.prefs.opacity != Some(self.opacity) {
                        self.prefs.opacity = Some(self.opacity);
                        self.save_prefs();
                        self.sync_opacity();
                    }
                } else {
                    self.write();
                }
            }
            Message::OwnOpacity(own) => {
                if own {
                    self.prefs.opacity = Some(self.opacity);
                    self.save_prefs();
                    self.sync_opacity();
                } else {
                    // Hand opacity back: put the theme's own maps back, then
                    // forget them so the next pin saves fresh ones.
                    self.prefs.opacity = None;
                    self.sync_opacity();
                    self.prefs.saved_dark = None;
                    self.prefs.saved_light = None;
                    self.save_prefs();
                    if let Some(alpha) = theme_alpha::current_alpha() {
                        self.opacity = Knob::Opacity.snap(alpha);
                    }
                }
            }
            Message::ToggleSection(section) => {
                if let Some(i) = self.open_sections.iter().position(|s| *s == section) {
                    self.open_sections.remove(i);
                } else {
                    self.open_sections.push(section);
                }
                self.prefs.open_sections = Section::ALL
                    .into_iter()
                    .filter(|s| self.open_sections.contains(s))
                    .map(|s| s.key().to_string())
                    .collect();
                self.save_prefs();
            }
            Message::Reset => {
                // Keep the switch and opacity where they are; only the look
                // goes back.
                // Window rules stay too.
                self.glass = LiquidGlass {
                    enabled: self.glass.enabled,
                    force_rules: std::mem::take(&mut self.glass.force_rules),
                    ..LiquidGlass::default()
                };
                self.write();
            }
            Message::Apps(AppsUpdate::Open(ids)) => {
                self.open_apps = ids;
                self.apps_unavailable = false;
            }
            Message::Apps(AppsUpdate::Unavailable(err)) => {
                tracing::warn!(%err, "Open app list unavailable");
                self.apps_unavailable = true;
            }
            Message::AllWindows(on) => {
                if on {
                    self.add_rule(ALL_WINDOWS.to_string());
                } else {
                    self.glass.force_rules.retain(|r| r.app_id != ALL_WINDOWS);
                    self.write();
                }
            }
            Message::AddRule(app_id) => self.add_rule(app_id),
            Message::RemoveRule(app_id) => {
                self.glass.force_rules.retain(|r| r.app_id != app_id);
                self.write();
            }
            Message::RuleOpacity(app_id, value) => {
                self.dragging = true;
                let value = snap_force_opacity(value);
                if let Some(rule) = self.glass.force_rules.iter_mut().find(|r| r.app_id == app_id)
                    && rule.opacity != value
                {
                    rule.opacity = value;
                    self.write();
                }
            }
            Message::RuleReleased => {
                self.dragging = false;
                self.write();
            }
            Message::TitleBars(on) => {
                self.glass.force_title_bars = on;
                self.write();
            }
            Message::OnlyWithGlass(on) => {
                self.glass.force_only_with_glass = on;
                self.write();
            }
            Message::TypedApp(text) => self.typed_app = text,
            Message::AddTyped => {
                let typed = std::mem::take(&mut self.typed_app);
                self.add_rule(typed);
            }
            Message::ToggleDetails => self.details_open = !self.details_open,
            Message::Dismiss => {
                self.failure = None;
                self.details_open = false;
            }
            Message::Report => {
                if let Some(f) = self.failure.as_ref() {
                    let title = format!("Liquid glass applet problem ({})", f.code);
                    let body = format!(
                        "Error code: {}\nApplet: orbit-applet-glass {}\nDetail: {}\n\nWhat were you doing when this happened?\n",
                        f.code,
                        env!("CARGO_PKG_VERSION"),
                        f.detail,
                    );
                    let url = format!(
                        "{ISSUES_URL}?title={}&body={}",
                        percent_encode(&title),
                        percent_encode(&body)
                    );
                    if let Err(err) = std::process::Command::new("xdg-open").arg(url).spawn() {
                        error!(?err, "Failed to open the browser");
                    }
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Self::Message> {
        self.core
            .applet
            .icon_button(ICON)
            .on_press_down(Message::TogglePopup)
            .into()
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        let Spacing {
            space_xxxs,
            space_xxs,
            space_s,
            ..
        } = theme::active().cosmic().spacing;
        let sep = || padded_control(divider::horizontal::default()).padding([space_xxs, space_s]);

        let mut list = column![];
        if let Some(failure) = self.failure_section(space_xxxs) {
            list = list.push(failure).push(sep());
        }

        list = list.push(padded_control(
            row!(
                column![
                    text::heading(fl!("liquid-glass")),
                    text::caption(fl!("liquid-glass-note")),
                ]
                .spacing(space_xxxs)
                .width(Length::Fill),
                toggler(self.glass.enabled).on_toggle(Message::Enable),
            )
            .spacing(12)
            .align_y(Alignment::Center),
        ));

        let mut content = column![].padding([8, 0]);
        if self.glass.enabled {
            for section in Section::ALL {
                list = list.push(sep()).push(self.section(section));
            }
            content = content
                .push(
                    container(scrollable(list).height(Length::Shrink))
                        .max_height(POPUP_MAX_HEIGHT - POPUP_FOOTER_RESERVE),
                )
                .push(sep())
                .push(menu_button(text::body(fl!("reset"))).on_press(Message::Reset));
        } else {
            content = content.push(list);
        }

        self.core
            .applet
            .popup_container(content)
            .limits(popup_limits())
            .into()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn popup_limits() -> Limits {
    Limits::NONE
        .min_width(POPUP_WIDTH)
        .max_width(POPUP_WIDTH)
        .min_height(1.0)
        .max_height(POPUP_MAX_HEIGHT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_links_are_encoded() {
        assert_eq!(percent_encode("a b&c=(1)"), "a%20b%26c%3D%281%29");
    }

    #[test]
    fn home_is_redacted() {
        if let Ok(home) = std::env::var("HOME")
            && !home.is_empty()
        {
            assert_eq!(redact(&format!("{home}/.config/x")), "~/.config/x");
        }
    }
}
