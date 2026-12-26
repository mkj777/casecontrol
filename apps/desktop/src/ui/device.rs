//! A device: its LEDs, large, where they are selected, and next to them what they show (ADR 0001 #19-#28, #41, #45).
//!
//! Colours go to the engine at once. A hardware mode has to wait for the device, so it goes out in a job; while one is
//! under way only the newest change waits behind it. Until the device has it, the page shows what was asked for
//! ([`DevicePage::wish`]), so that no older news from the device moves a control back.

use std::collections::BTreeSet;

use cc_core::{DeviceDescription, DeviceId, Mode, ModeCaps, ModeState, Rgb};
use cc_engine::{DeviceStatus, DeviceView};
use cc_ui::icons;
use cc_ui::style::{Align, Justify, Style};
use cc_ui::text::Wrap;
use cc_ui::theme::{self, ICON, MD, SM};
use cc_ui::ui::{Id, Place, Ui};
use cc_ui::widgets::{self as w, Entry, IconButton, NumberField, Tone};

use super::model::{self, Status, kind_icon, kind_label, set_mode, shown_colors, state_for};
use super::modes::ModeEditor;
use super::parts::{self, DIMMED, Message, brightness, icon_label, slider_field, status_icon};
use super::picker::Picker;
use super::preview::{Pick, Preview, Stroke};
use super::select::{self, Selection};
use super::{App, Page};
use crate::commands;

/// Width of the settings next to the picture.
const COLUMN: f32 = 300.0;
/// Room between the picture and the settings, on both sides of the line between them.
const GAP: f32 = 32.0;
/// Narrower than this the settings stand below the picture.
const SIDE_BY_SIDE: f32 = 700.0;

const SELECTION_HELP: &str =
    "Click an LED, drag across several, Ctrl-click to add. Right-click a zone to hide it.";

/// What the device is asked to show.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Wish {
    Colors(Vec<Rgb>),
    Mode(ModeState),
}

/// What waits until every change is with the device.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Task {
    HideZone(String, bool),
    Resize(usize, usize),
    Save,
    Release,
}

/// The entries of the mode menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Driven, but nothing is set. Never chosen.
    Off,
    /// The device's own light. Never chosen.
    Own,
    /// A colour per LED.
    Static,
    Mode(u32),
}

/// The state of the page.
#[derive(Debug)]
pub struct DevicePage {
    id: DeviceId,
    /// Tells the results of this visit from those of an earlier one.
    visit: u64,
    selection: Selection,
    stroke: Option<Stroke>,
    /// The colour the picker stands on.
    color: Rgb,
    picker: Picker,
    modes: ModeEditor,
    wish: Option<Wish>,
    /// A mode is on its way to the device.
    sending: bool,
    waiting: Option<Wish>,
    /// Waits for `sending`.
    next: Option<Task>,
    busy: bool,
    error: Option<String>,
    notice: Option<String>,
    /// The messages belong below the header, not into the column with the settings.
    at_top: bool,
    /// The zone the open menu is about.
    menu: usize,
    asking_to_save: bool,
}

/// What follows from the device for this pass.
struct Facts {
    view: DeviceView,
    status: Status,
    locked: bool,
    hidden_zones: BTreeSet<usize>,
    hidden: Selection,
    /// LEDs that are only white.
    fixed: Selection,
    /// The device has no other LEDs.
    only_fixed: bool,
}

impl Facts {
    fn desc(&self) -> &DeviceDescription {
        &self.view.description
    }

    /// The visible LEDs that take a colour.
    fn scope(&self) -> Selection {
        let all = 0..self.desc().led_count();
        all.filter(|i| !self.hidden.contains(i) && !self.fixed.contains(i))
            .collect()
    }

    /// White for a device that was never set, so that a first change does not look like "off".
    fn colors_to_start_with(&self) -> Vec<Rgb> {
        let v = &self.view;
        if !model::is_set(v) && v.colors.iter().all(|c| *c == Rgb::BLACK) {
            vec![Rgb::WHITE; v.colors.len()]
        } else {
            v.colors.clone()
        }
    }

    /// How bright white LEDs are drawn: what CaseControl drives follows its levels, a released device its own.
    fn intensity(&self, master: u8) -> f32 {
        let v = &self.view;
        if self.status != Status::Released {
            return f32::from(v.brightness) * f32::from(master) / 10_000.0;
        }
        let own = v
            .hardware
            .as_ref()
            .and_then(|h| Some((h.brightness?, v.description.mode(h.mode)?)));
        match own.map(|(b, mode)| (b, mode.brightness.as_ref().filter(|_| dims(mode)))) {
            Some((b, Some(range))) if *range.end() > 0 => b as f32 / *range.end() as f32,
            _ => 1.0,
        }
    }
}

fn dims(mode: &Mode) -> bool {
    mode.caps.contains(ModeCaps::BRIGHTNESS)
}

impl App {
    fn facts(&self, id: &DeviceId) -> Option<Facts> {
        let view = self
            .devices
            .devices
            .iter()
            .find(|d| d.description.info.id == *id)?
            .clone();
        let desc = &view.description;
        let hidden = self.devices.hidden.get(id);
        let hidden_zones = model::zones_named(desc, hidden.map_or(&[], |h| &h.zones));
        let mut lit = desc.zones.iter().filter(|z| z.len > 0).peekable();
        let status = if self.is_hidden(id) {
            Status::Hidden
        } else {
            Status::of(&view)
        };
        Some(Facts {
            locked: matches!(status, Status::Hidden | Status::Faulted),
            hidden: model::leds_of(desc, |z| hidden_zones.contains(&z)),
            fixed: model::leds_of(desc, |z| desc.zones[z].brightness_only),
            only_fixed: lit.peek().is_some() && lit.all(|z| z.brightness_only),
            status,
            hidden_zones,
            view,
        })
    }

    /// Opens the page of a device.
    pub(super) fn open_device(&mut self, id: &DeviceId) {
        let mut page = DevicePage {
            id: id.clone(),
            visit: self.visits,
            selection: Selection::new(),
            stroke: None,
            color: Rgb::WHITE,
            picker: Picker::default(),
            modes: ModeEditor::default(),
            wish: None,
            sending: false,
            waiting: None,
            next: None,
            busy: false,
            error: None,
            notice: None,
            at_top: false,
            menu: 0,
            asking_to_save: false,
        };
        if let Some(facts) = self.facts(id) {
            page.pick_up(&facts.view.colors);
        }
        self.device = Some(page);
    }

    pub(super) fn device_page(&mut self, ui: &mut Ui, width: f32) {
        self.with_device(|page, app| page.view(app, ui, width));
    }

    fn with_device(&mut self, f: impl FnOnce(&mut DevicePage, &mut Self)) {
        if let Some(mut page) = self.device.take() {
            f(&mut page, self);
            self.device = Some(page);
        }
    }

    /// The result of a job of the visit `visit`; the page may be another one by now.
    fn back_on_device(&mut self, visit: u64, f: impl FnOnce(&mut DevicePage, &mut Self)) {
        self.with_device(|page, app| {
            if page.visit == visit {
                f(page, app);
            }
        });
    }
}

impl DevicePage {
    // ---- changes ----------------------------------------------------------------------------------------------------

    fn ask(&mut self, app: &mut App, wish: Wish) {
        (self.error, self.notice, self.at_top) = (None, None, false);
        self.wish = Some(wish.clone());
        self.waiting = Some(wish);
        self.send(app);
    }

    /// Sends what waits, unless something is under way.
    fn send(&mut self, app: &mut App) {
        if self.sending {
            return;
        }
        match self.waiting.take() {
            Some(Wish::Colors(colors)) => {
                if let Err(err) = commands::set_direct(&app.core.state, &self.id, colors) {
                    self.error = Some(err);
                }
            }
            Some(Wish::Mode(mode)) => {
                self.sending = true;
                let (id, visit) = (self.id.clone(), self.visit);
                let work = move |core: &crate::core::Core| commands::set_mode(&core.state, &id, mode);
                app.core.job("cc-mode", work, move |app, done| {
                    app.back_on_device(visit, |page, app| {
                        page.sending = false;
                        // a newer change says itself whether it worked
                        if page.waiting.is_none() {
                            page.error = done.err().or(page.error.take());
                        }
                        page.send(app);
                    });
                });
                return;
            }
            None => {}
        }
        self.wish = None;
        app.read_device(&self.id);
        if let Some(task) = self.next.take() {
            self.run(app, task);
        }
    }

    /// Does `task` once every change is with the device; a release drops the ones that wait.
    fn start(&mut self, app: &mut App, task: Task) {
        self.busy = true;
        (self.error, self.notice) = (None, None);
        if task == Task::Release {
            self.waiting = None;
        }
        if self.sending {
            self.next = Some(task);
        } else {
            self.run(app, task);
        }
    }

    fn run(&mut self, app: &mut App, task: Task) {
        let (id, visit, saves) = (self.id.clone(), self.visit, task == Task::Save);
        let work = move |core: &crate::core::Core| {
            let state = &core.state;
            match task {
                Task::HideZone(zone, hidden) => commands::set_zone_hidden(state, &id, &zone, hidden),
                Task::Resize(zone, len) => commands::resize_zone(state, &id, zone, len),
                Task::Save => commands::save_to_hardware(state, &id),
                Task::Release => commands::release_device(state, &id),
            }
        };
        app.core.job("cc-device", work, move |app, done| {
            app.read_devices();
            app.back_on_device(visit, |page, _| {
                page.busy = false;
                page.asking_to_save = false;
                page.notice = (saves && done.is_ok()).then(|| "Saved to the device.".to_owned());
                page.error = done.err();
            });
        });
    }

    /// The picker takes the colour of the first selected LED, or of the first one.
    fn pick_up(&mut self, colors: &[Rgb]) {
        let first = self.selection.first().copied().unwrap_or(0);
        self.color = colors.get(first).copied().unwrap_or(Rgb::WHITE);
    }

    /// The colours a change starts from.
    fn colors(&self, facts: &Facts) -> Vec<Rgb> {
        match &self.wish {
            Some(Wish::Colors(colors)) => colors.clone(),
            _ => facts.view.colors.clone(),
        }
    }

    /// Shows `colors`, with the hidden zones black.
    fn show(&mut self, app: &mut App, facts: &Facts, colors: &[Rgb]) {
        self.ask(
            app,
            Wish::Colors(select::paint(colors, &facts.hidden, Rgb::BLACK)),
        );
    }

    /// Paints the selected LEDs, or all of them if none is. LEDs that are only white take no colour.
    fn paint(&mut self, app: &mut App, facts: &Facts, color: Rgb) {
        self.color = color;
        let on: Selection = if self.selection.is_empty() {
            facts.scope()
        } else {
            self.selection.difference(&facts.fixed).copied().collect()
        };
        if !on.is_empty() {
            let colors = select::paint(&self.colors(facts), &on, color);
            self.show(app, facts, &colors);
        }
    }

    /// What the levels of white LEDs show and start from: for a released device the light the preview draws, since
    /// the engine may still remember what CaseControl showed before.
    fn levels(&self, facts: &Facts, intensity: f32) -> Vec<Rgb> {
        if let Some(Wish::Colors(colors)) = &self.wish {
            return colors.clone();
        }
        let own = (facts.status == Status::Released)
            .then(|| shown_colors(&facts.view))
            .flatten();
        let Some(own) = own else {
            return facts.colors_to_start_with();
        };
        let dimmed = |c: Rgb| Rgb::white_level((f32::from(c.level_percent()) * intensity).round() as u8);
        own.iter()
            .enumerate()
            .map(|(i, c)| if facts.fixed.contains(&i) { dimmed(*c) } else { *c })
            .collect()
    }

    fn choice(&self, facts: &Facts) -> Choice {
        match &self.wish {
            Some(Wish::Colors(_)) => Choice::Static,
            Some(Wish::Mode(state)) => Choice::Mode(state.mode),
            None if facts.status == Status::Released => Choice::Own,
            None => match set_mode(&facts.view) {
                Some(state) => Choice::Mode(state.mode),
                None if model::is_set(&facts.view) => Choice::Static,
                // a hidden device is released as well
                None if matches!(facts.view.status, DeviceStatus::Released) => Choice::Own,
                None => Choice::Off,
            },
        }
    }

    // ---- the page ---------------------------------------------------------------------------------------------------

    fn view(&mut self, app: &mut App, ui: &mut Ui, width: f32) {
        let Some(facts) = app.facts(&self.id) else {
            ui.boxed(Style::row().pads(-8.0, 0.0, 0.0, 40.0), |ui| back(app, ui));
            if app.found {
                w::empty_state(ui, "Device not found", |ui| {
                    let text =
                        "This device is not connected any more, or its detector is switched off in Settings.";
                    ui.text_wrap(text, MD, theme::TEXT_MUTED);
                });
            }
            return;
        };
        let n = facts.desc().led_count();
        self.selection.retain(|i| *i < n && !facts.hidden.contains(i));
        let choice = self.choice(&facts);
        let mode = match choice {
            Choice::Mode(id) => model::hardware_modes(facts.desc()).find(|m| m.id == id),
            _ => None,
        };
        let colored = facts.desc().direct_mode.is_some() && !matches!(choice, Choice::Mode(_));
        let picks = colored && !facts.only_fixed;

        self.header(app, ui, &facts, mode);
        ui.space(0.0, 40.0);
        let mut messages: Vec<Message<'_>> = Vec::new();
        if facts.status == Status::Hidden {
            messages.push((
                Tone::Info,
                "This device is hidden, so CaseControl does not control it.",
                &["To unhide it, turn on Show hidden on the Lighting page and right-click the device."],
            ));
        }
        let fault = match &facts.view.status {
            DeviceStatus::Faulted { error } => {
                format!("CaseControl stopped talking to this device after an error: {error}")
            }
            _ => String::new(),
        };
        if !fault.is_empty() {
            messages.push((
                Tone::Error,
                &fault,
                &["Close other software that uses it or re-plug it, then press Rescan on the Lighting page to retry."],
            ));
        }
        if self.at_top {
            messages.extend(parts::error(&self.error));
            messages.extend(self.notice.as_deref().map(|n| (Tone::Info, n, &[][..])));
        }
        parts::messages(ui, &messages);
        if picks {
            self.selection_row(ui, &facts);
        }
        let beside = width >= SIDE_BY_SIDE;
        let (body, stage_w, side) = if beside {
            let side = Style::col().w(COLUMN + GAP + ui.hair(1.0)).rigid();
            (
                Style::row().align(Align::Stretch).gap(GAP),
                width - COLUMN - 2.0 * GAP - ui.hair(1.0),
                side.line_left(theme::BORDER).pads(GAP, 0.0, 0.0, 0.0),
            )
        } else {
            let side = Style::col().line_top(theme::BORDER).pads(0.0, GAP, 0.0, 0.0);
            (Style::col().gap(GAP), width, side)
        };
        let column = COLUMN.min(width);
        ui.boxed(body, |ui| {
            let stage = Style::col().justify(Justify::Center).pad2(0.0, 4.0);
            let stage = if beside { stage.w(stage_w).rigid() } else { stage };
            ui.boxed(stage, |ui| self.stage(app, ui, &facts, stage_w, picks));
            ui.boxed(side, |ui| {
                ui.boxed(Style::col().w(column).gap(24.0), |ui| {
                    self.settings(app, ui, &facts, column, choice, mode, (colored, picks));
                });
            });
        });
        self.dialogs(app, ui, &facts);
    }

    fn header(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts, mode: Option<&Mode>) {
        let info = &facts.desc().info;
        ui.boxed(Style::row().wrap().gaps(24.0, 16.0), |ui| {
            // the arrow itself stands on the edge of the page, not its button
            ui.boxed(
                Style::row().gap(12.0).min_w(0.0).pads(-8.0, 0.0, 0.0, 0.0),
                |ui| {
                    back(app, ui);
                    ui.icon(kind_icon(info.kind), ICON, theme::TEXT_MUTED);
                    w::title(ui, &info.name);
                    status_icon(ui, "device", facts.status);
                    device_info(ui, facts.desc());
                },
            );
            ui.boxed(Style::row().fill().gap(16.0).justify(Justify::End), |ui| {
                self.brightness(app, ui, facts, mode);
                ui.boxed(Style::row().gap(4.0).rigid(), |ui| {
                    let eye = if app.show_hidden_zones {
                        &icons::EYE
                    } else {
                        &icons::EYE_OFF
                    };
                    let hidden = IconButton::new("Show hidden", eye)
                        .pressed(app.show_hidden_zones)
                        .tooltip(Align::End);
                    if hidden.show(ui) {
                        app.show_hidden_zones = !app.show_hidden_zones;
                    }
                    self.actions(app, ui, facts);
                });
            });
        });
    }

    fn brightness(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts, mode: Option<&Mode>) {
        let dimmed = if self.wish.is_some() {
            mode
        } else {
            model::dimmed_mode(&facts.view)
        };
        let hint = if self.wish.is_none() && facts.view.takeover.is_none() {
            "Set a colour or mode first."
        } else if dimmed.is_some_and(|m| !dims(m)) {
            "This mode has no brightness setting."
        } else {
            ""
        };
        let off = facts.locked || !hint.is_empty();
        if let Some(slide) = brightness(ui, "Brightness", facts.view.brightness, hint, off) {
            let percent = slide.value as u8;
            if let Err(err) = commands::set_device_brightness(&app.core.state, &self.id, percent) {
                (self.error, self.at_top) = (Some(err), true);
            }
            app.read_device(&self.id);
        }
    }

    /// "More actions": what is needed rarely.
    fn actions(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts) {
        const NAME: &str = "More actions";
        let id = ui.id(NAME);
        let open = ui.is_open(id);
        let button = IconButton::new(NAME, &icons::ELLIPSIS)
            .expanded(open)
            .tooltip(Align::End);
        if button.show(ui) {
            ui.open(id, None, true);
        }
        let off = facts.locked || self.busy;
        let mut entries = vec![Entry::new("Release").disabled(off, "")];
        if model::can_save(facts.desc()) {
            entries.push(Entry::new("Save to device").disabled(off, ""));
        }
        match w::menu(ui, id, NAME, Place::Below(id, Align::End, 4.0), 0.0, &entries) {
            Some(0) => {
                self.at_top = true;
                self.start(app, Task::Release);
            }
            Some(_) => self.asking_to_save = true,
            None => {}
        }
    }

    /// How many LEDs are selected, and buttons to select all or none.
    fn selection_row(&mut self, ui: &mut Ui, facts: &Facts) {
        let text = match self.selection.len() {
            0 if facts.hidden_zones.is_empty() => "Whole device".to_owned(),
            0 => "All visible zones".to_owned(),
            1 => "1 LED selected".to_owned(),
            n => format!("{n} LEDs selected"),
        };
        ui.boxed(Style::row().gap(12.0).pads(0.0, 0.0, 0.0, 16.0), |ui| {
            let font = MD.tabular();
            // wide enough for every usual text, so that the buttons stay where they are
            let style = Style::row().min_w(15.0 * ui.measure("0", font));
            ui.text_in(Id::NONE, style, &text, font, Wrap::No, theme::TEXT);
            ui.boxed(Style::row().gap(4.0), |ui| {
                let all = IconButton::new("Select all", &icons::SQUARE_CHECK_BIG);
                if all.disabled(facts.locked).tooltip(Align::Start).show(ui) {
                    self.selection = facts.scope();
                    self.pick_up(&self.colors(facts));
                }
                let none = IconButton::new("Select none", &icons::SQUARE_DASHED);
                if none.disabled(facts.locked).tooltip(Align::Start).show(ui) {
                    self.selection.clear();
                    self.pick_up(&self.colors(facts));
                }
                IconButton::new("Help", &icons::CIRCLE_QUESTION_MARK)
                    .help(SELECTION_HELP, Align::Start)
                    .show(ui);
            });
        });
    }

    fn stage(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts, width: f32, picks: bool) {
        let colors = match &self.wish {
            Some(Wish::Colors(colors)) => Some(colors.clone()),
            _ => shown_colors(&facts.view).map(<[Rgb]>::to_vec),
        };
        let before = self.selection.clone();
        let pick = Pick {
            selection: &mut self.selection,
            stroke: &mut self.stroke,
        };
        let asked = Preview {
            desc: facts.desc(),
            colors: colors.as_deref(),
            hidden: &facts.hidden_zones,
            intensity: facts.intensity(app.devices.lighting.master_brightness),
            w: width,
        }
        .large(
            ui,
            app.show_hidden_zones,
            (picks && !facts.locked).then_some(pick),
        );
        if self.selection != before {
            self.pick_up(&self.colors(facts));
            ui.refresh();
        }
        let menu = ui.id("zone menu");
        if let Some((zone, at)) = asked.filter(|_| !self.busy) {
            self.menu = zone;
            ui.open(menu, Some(at), true);
        }
        let Some(zone) = facts.desc().zones.get(self.menu) else {
            return;
        };
        let hidden = facts.hidden_zones.contains(&self.menu);
        let entry = Entry::new(if hidden { "Unhide zone" } else { "Hide zone" });
        let place = Place::Below(menu, Align::Start, 0.0);
        if w::menu(ui, menu, &zone.name, place, 0.0, &[entry]).is_some() {
            self.at_top = true;
            self.start(app, Task::HideZone(zone.name.clone(), !hidden));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn settings(
        &mut self,
        app: &mut App,
        ui: &mut Ui,
        facts: &Facts,
        width: f32,
        choice: Choice,
        mode: Option<&Mode>,
        (colored, picks): (bool, bool),
    ) {
        let (locked, off) = (facts.locked, facts.locked || self.busy);
        if let Some(to) = mode_menu(ui, facts, width, choice, off) {
            match to {
                Choice::Static => {
                    let start = match &self.wish {
                        Some(Wish::Colors(colors)) => colors.clone(),
                        _ => facts.colors_to_start_with(),
                    };
                    self.show(app, facts, &start);
                    self.pick_up(&start);
                }
                Choice::Mode(id) => {
                    if let Some(mode) = facts.desc().mode(id) {
                        self.ask(app, Wish::Mode(state_for(&facts.view, mode)));
                    }
                }
                Choice::Off | Choice::Own => {}
            }
        }
        if picks && let Some(p) = self.picker.show(ui, width, self.color, locked) {
            self.paint(app, facts, p.color);
        }
        if colored {
            self.white_levels(app, ui, facts);
        } else if let Some(mode) = mode {
            let state = match &self.wish {
                Some(Wish::Mode(state)) if state.mode == mode.id => state.clone(),
                _ => state_for(&facts.view, mode),
            };
            if let Some(next) = self.modes.show(ui, width, mode, &state, off) {
                self.ask(app, Wish::Mode(next));
            }
        }
        if !self.at_top && (self.error.is_some() || self.notice.is_some()) {
            ui.boxed(Style::col().gap(12.0), |ui| {
                if let Some(error) = &self.error {
                    w::notice(ui, Tone::Error, error, &[]);
                }
                if let Some(notice) = &self.notice {
                    w::notice(ui, Tone::Info, notice, &[]);
                }
            });
        }
        self.led_counts(app, ui, facts, off);
    }

    /// One slider for every LED that is only white (ADR 0001 #41).
    fn white_levels(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts) {
        let desc = facts.desc();
        let fixed = desc.zones.iter().enumerate();
        let fixed: Vec<_> = fixed
            .filter(|(i, z)| z.brightness_only && !facts.hidden_zones.contains(i))
            .flat_map(|(_, z)| model::leds(desc, z).map(move |led| (z, led)))
            .collect();
        if fixed.is_empty() {
            return;
        }
        let master = app.devices.lighting.master_brightness;
        let mut levels = self.levels(facts, facts.intensity(master));
        let mut changed = false;
        ui.boxed(Style::col().gap(12.0), |ui| {
            for (zone, led) in fixed {
                let label = if zone.len == 1 {
                    zone.name.clone()
                } else {
                    format!("{}: {}", zone.name, desc.leds[led].name)
                };
                let Some(level) = levels.get_mut(led) else {
                    continue;
                };
                let percent = u32::from(level.level_percent());
                if let Some(s) = slider_field(ui, &label, percent, (0, 100), " %", facts.locked) {
                    *level = Rgb::white_level(s.value as u8);
                    changed = true;
                }
            }
        });
        if changed {
            self.show(app, facts, &levels);
        }
    }

    /// How many LEDs hang on a connector.
    fn led_counts(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts, off: bool) {
        let zones = facts.desc().zones.iter().enumerate();
        let shown: Vec<_> = zones
            .filter_map(|(i, z)| Some((i, z, z.resizable.as_ref()?, facts.hidden_zones.contains(&i))))
            .filter(|(.., hidden)| app.show_hidden_zones || !hidden)
            .collect();
        if shown.is_empty() {
            return;
        }
        let mut to = None;
        ui.boxed(Style::col().gap(16.0).pads(0.0, 16.0, 0.0, 0.0), |ui| {
            w::heading(ui, "LED count");
            ui.boxed(Style::col().gap(12.0), |ui| {
                for (i, zone, range, hidden) in shown {
                    let fade = if hidden { DIMMED } else { 1.0 };
                    let name = format!("LED count of {}", zone.name);
                    ui.boxed(Style::col().gap(8.0), |ui| {
                        ui.boxed(Style::row().fade(fade), |ui| {
                            ui.text_cut(&zone.name, MD, theme::TEXT_MUTED);
                        });
                        ui.boxed(Style::row().gap(12.0), |ui| {
                            let len = ui.boxed(Style::row().fade(fade), |ui| {
                                NumberField {
                                    name: &name,
                                    value: zone.len as i64,
                                    min: *range.start() as i64,
                                    max: *range.end() as i64,
                                    disabled: off || hidden,
                                }
                                .show(ui)
                            });
                            to = to.or(len.map(|len| (i, len as usize)));
                            if hidden {
                                status_icon(ui, i, Status::Hidden);
                            }
                        });
                    });
                }
            });
        });
        if let Some((zone, len)) = to {
            self.at_top = false;
            self.start(app, Task::Resize(zone, len));
        }
    }

    fn dialogs(&mut self, app: &mut App, ui: &mut Ui, facts: &Facts) {
        if !self.asking_to_save || facts.locked {
            return;
        }
        let text = [
            "This writes the current mode into the device's flash memory, so the device shows it on its own, even \
             without CaseControl.",
            "Flash memory wears with every write. Save only a setup you want to keep.",
        ];
        match w::confirm(ui, "Save to device?", &text, "Save to device", true, self.busy) {
            Some(true) => {
                self.at_top = true;
                self.start(app, Task::Save);
            }
            Some(false) => self.asking_to_save = false,
            None => {}
        }
    }
}

fn back(app: &mut App, ui: &mut Ui) {
    if IconButton::new("Lighting", &icons::ARROW_LEFT)
        .key(ui.id("back"))
        .tooltip(Align::Start)
        .show(ui)
    {
        app.go = Some(Page::Lighting);
    }
}

fn device_info(ui: &mut Ui, desc: &DeviceDescription) {
    const NAME: &str = "Device info";
    let (id, info) = (ui.id(NAME), &desc.info);
    let open = ui.is_open(id);
    if IconButton::new(NAME, &icons::INFO)
        .expanded(open)
        .tooltip(Align::Start)
        .show(ui)
    {
        ui.open(id, None, false);
    }
    w::popover(ui, id, NAME, Align::Start, |ui| {
        let mut names = vec!["Kind", "Vendor", "Id", "Firmware", "LEDs"];
        names.retain(|n| *n != "Firmware" || info.firmware.is_some());
        w::pairs(ui, SM, &names, |ui, i| match names[i] {
            "Kind" => ui.text_wrap(&kind_label(info.kind), SM, theme::TEXT),
            "Vendor" => ui.text_wrap(&info.vendor, SM, theme::TEXT),
            "Id" => ui.text_select("id", info.id.as_str(), SM.mono(), theme::TEXT),
            "Firmware" => {
                let firmware = info.firmware.as_deref().unwrap_or_default();
                ui.text_select("firmware", firmware, SM.mono(), theme::TEXT);
            }
            _ => ui.text(&desc.led_count().to_string(), SM.tabular(), theme::TEXT),
        });
    });
}

/// The menu with what the device can show. Returns a newly chosen entry.
fn mode_menu(ui: &mut Ui, facts: &Facts, width: f32, now: Choice, off: bool) -> Option<Choice> {
    let own = match model::own_mode(&facts.view) {
        Some(mode) => format!("Own lighting ({})", mode.name),
        None => "Own lighting".to_owned(),
    };
    let mut entries: Vec<(&str, Choice)> = Vec::new();
    match now {
        Choice::Off => entries.push(("Off", now)),
        Choice::Own => entries.push((&own, now)),
        _ => {}
    }
    if facts.desc().direct_mode.is_some() {
        entries.push(("Static (per LED)", Choice::Static));
    }
    entries.extend(model::hardware_modes(facts.desc()).map(|m| (m.name.as_str(), Choice::Mode(m.id))));
    let labels: Vec<_> = entries
        .iter()
        .map(|(label, choice)| (*label, matches!(choice, Choice::Off | Choice::Own)))
        .collect();
    let chosen = entries.iter().position(|(_, c)| *c == now).unwrap_or(usize::MAX);
    ui.boxed(Style::row().gap(12.0), |ui| {
        icon_label(ui, &icons::WAND, "Mode");
        w::select(ui, "Mode", &labels, chosen, Some(width - ICON - 12.0), off)
    })
    .map(|i| entries[i].1)
}
