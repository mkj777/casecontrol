//! The panel's first view (ADR 0001 #50): the profiles, one set of controls for colour and brightness, and the devices.
//!
//! The controls always act on what is chosen in the list below them: everything, or one device. A device's switch
//! turns its light off and on again; that is its brightness 0, so its colours stay.

use std::rc::Rc;
use std::time::Duration;

use cc_core::{DeviceId, Effect, EffectKind, Rgb, ZoneKind};
use cc_ui::geom::{Color, Rect};
use cc_ui::icon::Icon;
use cc_ui::icons;
use cc_ui::style::{Align, Justify, Style};
use cc_ui::text::Wrap;
use cc_ui::theme::{self, ICON_SM, MD, ROUND, SM};
use cc_ui::ui::{Access, Draw, Id, Key, Place, Role, Ui};
use cc_ui::widgets::{self as w, Button, Dimmer, Entry, IconButton, Tone};

use super::changes::{Task, Wish};
use super::color::{average, distinct, lamp, paint};
use super::facts::{Facts, Look};
use super::model::{self, Status, family_label, kind_icon};
use super::parts::{DIMMED, back};
use super::picker::{Picked, hex};
use super::{App, Page};
use crate::commands;

/// Room at the sides of the panel, and between its parts.
pub const SIDE: f32 = 16.0;
pub const GAP: f32 = 14.0;
/// The rows of lists reach this far beyond the other content.
pub const OUT: f32 = 8.0;
/// Height of a row of the list.
const ROW: f32 = 35.0;
/// Size of the band that shows a device's colours.
const BAND: (f32, f32) = (96.0, 10.0);
/// How long a moving picture stands: about 30 a second, and only while the panel is open.
pub const PICTURE: Duration = Duration::from_millis(33);
/// Below this height the whole view scrolls, not only the list of devices.
const TIGHT: f32 = 560.0;
/// The settings of an effect need this much more.
const SETTINGS: f32 = 230.0;

/// What the menu of effects offers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Offer {
    Solid,
    /// An effect of CaseControl, the same on every device.
    Effect(EffectKind),
    /// One of the chosen device's own effects, by its name.
    BuiltIn(String),
    /// Something that is shown but cannot be chosen.
    Shown(&'static str),
}

impl Offer {
    fn label(&self) -> &str {
        match self {
            Self::Solid => "Solid",
            Self::Effect(kind) => kind.name(),
            Self::BuiltIn(name) => name,
            Self::Shown(what) => what,
        }
    }
}

/// The effects for `on`, and the number of the one that is shown: those of CaseControl, and for one device also its own.
fn offers(on: &[&Facts]) -> (Vec<Offer>, usize) {
    let mut all = vec![Offer::Solid];
    if on.iter().any(|f| f.can_play()) {
        // nothing would be seen on white lamps of an effect that only changes the colour
        let seen = |k: &EffectKind| {
            !matches!(k, EffectKind::Cycle | EffectKind::Wave) || on.iter().any(|f| !f.only_fixed)
        };
        all.extend(EffectKind::ALL.into_iter().filter(seen).map(Offer::Effect));
    }
    if let [one] = on {
        let own: Vec<_> = model::effects(one.desc())
            .map(|m| Offer::BuiltIn(m.name.clone()))
            .collect();
        if !own.is_empty() && all.len() > 1 {
            all.push(Offer::Shown("Built into the device"));
        }
        all.extend(own);
    }
    let now = if on.iter().all(|f| f.look == Look::Own) {
        Offer::Shown("Own lighting")
    } else if on.iter().all(|f| f.look == Look::Solid) {
        Offer::Solid
    } else if let Some(effect) = played(on) {
        Offer::Effect(effect.kind)
    } else if let [one] = on
        && let Some((mode, _)) = one.effect()
    {
        Offer::BuiltIn(mode.name.clone())
    } else {
        Offer::Shown("Mixed")
    };
    let at = all.iter().position(|o| *o == now).unwrap_or_else(|| {
        all.insert(0, now);
        0
    });
    (all, at)
}

/// The first few of `colors` that look different: an effect does not breathe through six shades of one gradient.
fn apart(colors: &[Rgb]) -> Vec<Rgb> {
    let far = |a: Rgb, b: Rgb| {
        let channels = [(a.r, b.r), (a.g, b.g), (a.b, b.b)];
        channels.iter().any(|(a, b)| a.abs_diff(*b) > 90)
    };
    let mut out: Vec<Rgb> = Vec::new();
    for c in colors {
        if out.len() < 4 && out.iter().all(|o| far(*o, *c)) {
            out.push(*c);
        }
    }
    out
}

/// The effect of CaseControl that all of `on` show that can. Its settings are those of the first one.
fn played<'f>(on: &[&'f Facts]) -> Option<&'f Effect> {
    let mut can = on.iter().filter(|f| f.can_play()).map(|f| f.plays());
    let first = can.next()??;
    can.all(|e| e.is_some_and(|e| e.kind == first.kind))
        .then_some(first)
}

/// The colours of a device's zones for its band, dimmed as the light is: a key grid by its columns.
fn bands(f: &Facts, colors: &[Rgb], level: f32) -> Vec<(f32, Rc<[Color]>)> {
    let desc = f.desc();
    let of = |i: usize| colors.get(i).copied().unwrap_or(Rgb::BLACK);
    let zones = desc.zones.iter().enumerate();
    zones
        .filter(|(i, z)| z.len > 0 && !f.dark_zones.contains(i))
        .map(|(_, zone)| {
            let leds = model::leds(desc, zone);
            let shown: Vec<Rgb> = match &zone.kind {
                ZoneKind::Single => vec![of(leds.start)],
                ZoneKind::Linear => leds.map(of).collect(),
                ZoneKind::Matrix { width, map, .. } => (0..*width as usize)
                    .filter_map(|x| {
                        let column = map.iter().skip(x).step_by((*width as usize).max(1));
                        let keys: Vec<Rgb> = column
                            .flatten()
                            .map(|led| of(leds.start + *led as usize))
                            .collect();
                        (!keys.is_empty()).then(|| average(&keys))
                    })
                    .collect(),
            };
            // a single lamp is still seen next to a long strip
            let share = (shown.len() as f32).clamp(5.0, 24.0);
            (share, shown.into_iter().map(|c| lamp(c, level)).collect())
        })
        .collect()
}

impl App {
    /// The chosen device, if it is one that can be controlled; else everything is chosen.
    fn chosen<'f>(&self, all: &'f [Facts]) -> Option<&'f Facts> {
        let id = self.chosen.as_ref()?;
        all.iter().find(|f| f.id() == id)
    }

    fn master(&self) -> u8 {
        self.devices.lighting.master_brightness
    }

    pub(super) fn home_page(&mut self, ui: &mut Ui) {
        // a device that was just left alone stays where it is
        let folded = |f: &Facts| f.status == Status::Hidden && !self.stay.contains(f.id());
        let (left, all): (Vec<_>, Vec<_>) = self.all_facts().into_iter().partition(folded);
        let width = ui.size().0 - 2.0 * SIDE;
        let plays = all.iter().any(|f| f.plays().is_some());
        let tight = ui.most() < TIGHT + if plays { SETTINGS } else { 0.0 };
        let page = ui.id(("home", self.visits));
        let outer = if tight {
            Style::col().fill().scroll()
        } else {
            Style::col().fill()
        };
        ui.named(page, outer, |ui| {
            let head = Style::col().rigid().gap(GAP).pads(SIDE, SIDE, SIDE, 0.0);
            ui.boxed(head, |ui| {
                self.tiles(ui, width, &all);
                self.messages(ui);
                if all.is_empty() {
                    self.nothing(ui, &left);
                } else {
                    self.controls(ui, width, &all);
                }
            });
            let list = Style::col().pads(OUT, GAP, OUT, 0.0);
            let list = if tight { list } else { list.fill().scroll() };
            ui.named(page.with("list"), list, |ui| self.device_list(ui, &all, &left));
        });
        self.foot(ui);
        self.device_dialogs(ui);
    }

    // ---- colour and brightness --------------------------------------------------------------------------------------

    fn controls(&mut self, ui: &mut Ui, width: f32, all: &[Facts]) {
        let chosen = self.chosen(all);
        let on: Vec<&Facts> = match chosen {
            Some(one) => vec![one],
            None => all.iter().filter(|f| !f.locked()).collect(),
        };
        self.title_row(ui, chosen, &on, false);
        if let Some(DeviceFault { error }) = chosen.and_then(fault) {
            let text = format!("CaseControl stopped talking to this device after an error: {error}");
            let what = "Close other software that uses it or plug it in again, then look again.";
            w::notice_with(ui, Tone::Error, &text, &[what], |ui| self.look_again(ui));
            return;
        }
        self.color_controls(ui, width, chosen, &on);
    }

    /// The disc, the settings of an effect and the brightness bar for the devices `on`: the `chosen` one, or all.
    pub(super) fn color_controls(&mut self, ui: &mut Ui, width: f32, chosen: Option<&Facts>, on: &[&Facts]) {
        let locked = on.is_empty() || on.iter().all(|f| f.locked());
        let only_white = on.iter().all(|f| f.only_fixed);
        // in the first view the disc stays in any case, so that the list below does not move
        if !only_white || self.page == Page::Home {
            let colors = self.colors_of(chosen, on);
            let picked = self.picker.show(ui, width, &colors, only_white, locked);
            if let Some(picked) = picked {
                self.recolor(chosen, on, picked);
            }
        }
        if let Some(f) = chosen
            && let Some((mode, state)) = f.effect()
            && let Some((next, done)) = self.effect.show(ui, mode, state, f.locked())
        {
            self.remember(done);
            self.ask(f.id(), Wish::Mode(next));
        }
        if let Some(effect) = played(on)
            && let Some((next, done)) = self.effect.show_ours(ui, effect, !only_white, locked)
        {
            self.remember(done);
            self.play(on, &next);
        }
        self.brightness_bar(ui, width, chosen, on);
    }

    /// What is chosen, its effect, and its colour as text; with the arrow back in the view of a device.
    pub(super) fn title_row(&mut self, ui: &mut Ui, chosen: Option<&Facts>, on: &[&Facts], inner: bool) {
        let title = chosen.map_or("Everything", |f| f.name.as_str());
        let locked = on.is_empty() || on.iter().all(|f| f.locked());
        ui.boxed(Style::row().gap(8.0).min_h(theme::CONTROL_SM), |ui| {
            if inner {
                back(self, ui);
            }
            w::title(ui, title);
            if self.can_undo() {
                let undo = IconButton::new("Undo", &icons::UNDO_2).tooltip(Align::End);
                if undo.show(ui) {
                    self.undo();
                }
            }
            let (offers, now) = offers(on);
            if offers.len() > 1 && !on.is_empty() {
                let labels: Vec<_> = (offers.iter())
                    .map(|o| (o.label(), matches!(o, Offer::Shown(_))))
                    .collect();
                if let Some(to) = w::select(ui, "Effect", &labels, now, Align::End, locked) {
                    self.show_effect(chosen, on, &offers[to]);
                }
            }
            // an effect without colours has nothing to say here
            let colors = self.colors_of(chosen, on);
            let colorful = on
                .iter()
                .any(|f| f.effect().is_none_or(|(mode, _)| model::takes_colors(mode)));
            let only_white = on.iter().all(|f| f.only_fixed);
            if colorful
                && !only_white
                && let Some(color) = hex(ui, &colors, locked)
            {
                self.recolor(chosen, on, Picked::exact(color));
            }
        });
    }

    /// The colours the disc shows: those of the chosen device (of an effect with several the one that is being
    /// changed), or of everything whose light is on.
    fn colors_of(&self, chosen: Option<&Facts>, on: &[&Facts]) -> Vec<Rgb> {
        if let Some(effect) = played(on) {
            let i = self.effect.color.min(effect.colors.len().saturating_sub(1));
            return effect.colors.get(i).copied().into_iter().collect();
        }
        if let Some(f) = chosen {
            return match f.effect() {
                Some((mode, _)) if !model::takes_colors(mode) => Vec::new(),
                Some((mode, state)) if !model::per_led(mode) => {
                    let i = self.effect.color.min(state.colors.len().saturating_sub(1));
                    state.colors.get(i).copied().into_iter().collect()
                }
                _ => f.shown(),
            };
        }
        let lamps = |f: &&&Facts| !f.only_fixed || on.iter().all(|f| f.only_fixed);
        let lit: Vec<_> = on.iter().filter(lamps).filter(|f| f.is_on()).collect();
        distinct(lit.into_iter().flat_map(|f| f.shown()))
    }

    /// Shows a colour on the devices `on`: the `chosen` one, or all. Black turns their light off, and their colours
    /// stay.
    fn recolor(&mut self, chosen: Option<&Facts>, on: &[&Facts], picked: Picked) {
        if picked.color == Rgb::BLACK {
            return match chosen {
                Some(f) => self.switch_device(f, false),
                None => self.switch_all(false, on),
            };
        }
        // the chosen colour of the effect
        if let Some(effect) = played(on) {
            let mut effect = effect.clone();
            let i = self.effect.color.min(effect.colors.len().saturating_sub(1));
            match effect.colors.get_mut(i) {
                Some(color) => *color = picked.color,
                None => effect.colors = vec![picked.color],
            }
            self.remember(picked.done);
            self.light_up(chosen);
            return self.play(on, &effect);
        }
        if let Some(f) = chosen
            && let Some((mode, state)) = f.effect()
            && model::takes_colors(mode)
            && !model::per_led(mode)
            && state.colors.len() > 1
        {
            let mut state = state.clone();
            let i = self.effect.color.min(state.colors.len() - 1);
            state.colors[i] = picked.color;
            self.remember(picked.done);
            self.light_up(chosen);
            return self.ask(f.id(), Wish::Mode(state));
        }
        self.remember(picked.done);
        self.light_up(chosen);
        for f in on {
            if let Some(wish) = f.recolored(picked.color) {
                self.ask(f.id(), wish);
            }
        }
    }

    fn show_effect(&mut self, chosen: Option<&Facts>, on: &[&Facts], offer: &Offer) {
        self.remember(true);
        self.light_up(chosen);
        self.effect.color = 0;
        if let Offer::Effect(kind) = offer {
            let colorful = on.iter().filter(|f| !f.only_fixed);
            let shown: Vec<Rgb> = colorful.flat_map(|f| f.shown()).collect();
            let before = on.iter().find_map(|f| f.plays());
            let mut effect = kind.start(&apart(&shown));
            // one device alone does not wait for the others
            effect.across = before.map_or(chosen.is_none(), |e| e.across);
            effect.way = before.map_or(effect.way, |e| e.way);
            return self.play(on, &effect);
        }
        for f in on {
            let wish = match offer {
                Offer::Shown(_) | Offer::Effect(_) => None,
                Offer::Solid if f.look == Look::Solid => None,
                Offer::Solid => f.stilled(),
                Offer::BuiltIn(name) => model::effects(f.desc())
                    .find(|m| m.name == *name)
                    .map(|m| Wish::Mode(model::state_for(&f.view, m))),
            };
            if let Some(wish) = wish {
                self.ask(f.id(), wish);
            }
        }
    }

    /// Shows an effect of CaseControl on the devices that can.
    fn play(&mut self, on: &[&Facts], effect: &Effect) {
        for f in on.iter().filter(|f| f.can_play()) {
            self.ask(f.id(), Wish::Effect(effect.clone()));
        }
    }

    fn brightness_bar(&mut self, ui: &mut Ui, width: f32, chosen: Option<&Facts>, on: &[&Facts]) {
        let why = chosen.map_or("", Facts::fixed_brightness);
        let bar = Dimmer {
            name: "Brightness",
            percent: chosen.map_or_else(|| self.master(), Facts::percent),
            w: width,
            disabled: on.is_empty() || !why.is_empty() || chosen.is_some_and(Facts::locked),
        };
        ui.boxed(Style::col().gap(6.0), |ui| {
            if let Some(slide) = bar.show(ui) {
                self.remember(slide.done);
                if let Some(f) = chosen.filter(|f| f.dims_only_directly())
                    && let Some(wish) = f.stilled()
                {
                    self.ask(f.id(), wish);
                }
                self.dim(chosen.map(Facts::id), slide.value as u8, slide.done);
                if let Some(f) = chosen
                    && let Some(wish) = f.levelled()
                {
                    self.ask(f.id(), wish);
                }
            }
            if !why.is_empty() {
                ui.text_wrap(why, SM, theme::TEXT_MUTED);
            }
        });
    }

    /// Changes the brightness of a device, or of everything.
    pub(super) fn dim(&mut self, id: Option<&DeviceId>, percent: u8, done: bool) {
        let state = &self.core.state;
        self.error = match id {
            Some(id) => commands::set_device_brightness(state, id, percent).err(),
            None => commands::set_master_brightness(state, percent).err(),
        };
        if let Some(id) = id {
            return self.read_device(id);
        }
        self.read_devices();
        if done {
            self.core.job(
                "cc-settings",
                move |core| commands::save_master_brightness(&core.state, percent),
                |app, saved| app.error = saved.err().or(app.error.take()),
            );
        }
    }

    // ---- light on and off -------------------------------------------------------------------------------------------

    /// Turns the light of a device off or on. Off is brightness 0, so everything else stays as it is.
    pub(super) fn switch_device(&mut self, f: &Facts, on: bool) {
        self.remember(true);
        let (id, now) = (f.id(), f.view.brightness);
        if !on {
            if now > 0 {
                self.levels.insert(Some(id.clone()), now);
            }
            return self.dim(Some(id), 0, true);
        }
        let before = self.levels.remove(&Some(id.clone())).unwrap_or(100);
        self.dim(Some(id), if now > 0 { now } else { before }, true);
        // nothing would be seen of black or of an effect that only turns the light off
        let color = self.core.state.settings().default_color;
        if f.is_dark()
            && let Some(wish) = f.lit(color)
        {
            self.ask(id, wish);
        }
        if self.master() == 0 {
            self.light_master();
        }
    }

    fn switch_all(&mut self, on: bool, devices: &[&Facts]) {
        self.remember(true);
        if !on {
            self.levels.insert(None, self.master());
            return self.dim(None, 0, true);
        }
        if self.master() == 0 {
            self.light_master();
        }
        if devices.iter().any(|f| f.status == Status::Released) {
            self.error = commands::take_over_all(&self.core.state).err();
            self.read_devices();
        }
    }

    fn light_master(&mut self) {
        let before = self.levels.remove(&None).filter(|l| *l > 0).unwrap_or(100);
        self.dim(None, before, true);
    }

    /// A picked colour is to be seen: turns the light on if it is off. With everything chosen, single devices stay
    /// off.
    pub(super) fn light_up(&mut self, chosen: Option<&Facts>) {
        if self.master() == 0 {
            self.light_master();
        }
        if let Some(f) = chosen.filter(|f| f.view.brightness == 0) {
            let before = self.levels.remove(&Some(f.id().clone())).unwrap_or(100);
            self.dim(Some(f.id()), before, true);
        }
    }

    // ---- the devices ------------------------------------------------------------------------------------------------

    fn device_list(&mut self, ui: &mut Ui, all: &[Facts], left: &[Facts]) {
        let access = Access::new(Role::List, "Devices");
        let list = Style::col().pads(0.0, 0.0, 0.0, OUT);
        let list = if self.scanning {
            list.fade(0.5).inert()
        } else {
            list
        };
        ui.told(Id::NONE, list, access, |ui| {
            if !all.is_empty() {
                self.everything_row(ui, all);
            }
            for f in all {
                self.device_row(ui, f);
            }
            self.the_rest(ui, left);
        });
    }

    fn everything_row(&mut self, ui: &mut Ui, all: &[Facts]) {
        let id = ui.id("everything");
        if ui.clicked(id) {
            self.choose(None);
        }
        let menu = id.with("menu");
        if let Some(at) = ui.menu_asked(id) {
            ui.open(menu, Some(at), true);
        }
        let here = self.chosen(all).is_none();
        let on: Vec<&Facts> = all.iter().filter(|f| !f.locked()).collect();
        let access = Access::new(Role::RadioButton, "Everything").checked(here);
        ui.told(id, row(ui, id, here).click().focus().menu(), access, |ui| {
            label(ui, &icons::LAYOUT_GRID, "Everything", 1.0);
            let lit = self.master() > 0 && on.iter().any(|f| f.status == Status::Active);
            if let Some(to) = w::toggle(ui, "Everything on", lit, on.is_empty()) {
                self.switch_all(to, &on);
            }
        });
        let driven = on.iter().any(|f| f.status == Status::Active);
        let entries = [Entry::new("Release all devices").disabled(!driven, "")];
        let place = Place::Below(id, Align::Start, 0.0);
        if w::menu(ui, menu, "Everything", place, 0.0, &entries).is_some() {
            self.release_all();
        }
    }

    fn device_row(&mut self, ui: &mut Ui, f: &Facts) {
        let id = ui.id(("device", f.id()));
        let left_alone = f.status == Status::Hidden;
        if !left_alone && ui.clicked(id) {
            self.choose(Some(f.id().clone()));
        }
        let menu = id.with("menu");
        if let Some(at) = ui.menu_asked(id) {
            ui.open(menu, Some(at), true);
        }
        let here = self.chosen.as_ref() == Some(f.id());
        let mut style = row(ui, id, here && !left_alone).menu();
        if !left_alone {
            style = style.click().focus();
        }
        let fade = if left_alone { DIMMED } else { 1.0 };
        let level = f32::from(f.view.brightness) * f32::from(self.master()) / 10_000.0;
        let access = Access::new(Role::RadioButton, f.name.as_str())
            .value(f.status.word())
            .checked(here)
            .disabled(left_alone);
        ui.told(id, style, access, |ui| {
            label(ui, kind_icon(f.desc().info.kind), &f.name, fade);
            if f.status == Status::Faulted {
                ui.icon(&icons::TRIANGLE_ALERT, 16.0, theme::DANGER);
            } else if !left_alone {
                shown(ui, f, level);
                let name = format!("Single LEDs of {}", f.name);
                let leds = IconButton::new(&name, &icons::CHEVRON_RIGHT).tooltip(Align::End);
                if leds.show(ui) {
                    self.go = Some(Page::Leds(f.id().clone()));
                }
            }
            let name = format!("{} on", f.name);
            let busy = self.is_busy(f.id()) || f.status == Status::Faulted;
            let lit = f.is_on() && self.master() > 0;
            match w::toggle(ui, &name, lit, busy) {
                Some(true) if left_alone => self.start(f.id(), Task::Leave(false)),
                Some(to) => self.switch_device(f, to),
                None => {}
            }
        });
        if ui.is_open(menu) {
            self.device_menu(ui, menu, Place::Below(id, Align::Start, 0.0), f, true);
        }
    }

    /// What is needed rarely, at the pointer or below a button.
    pub(super) fn device_menu(&mut self, ui: &mut Ui, id: Id, place: Place, f: &Facts, leds: bool) {
        let off = f.locked() || self.is_busy(f.id());
        let alone = f.status == Status::Hidden;
        let mut entries = Vec::new();
        if leds {
            entries.push((Entry::new("Single LEDs").disabled(f.locked(), ""), 0));
        }
        if model::can_save(f.desc()) {
            entries.push((Entry::new("Save to device").disabled(off, ""), 1));
        }
        let driven = f.status == Status::Active;
        entries.push((
            Entry::new("Release until the next change").disabled(off || !driven, ""),
            2,
        ));
        let leave = if alone {
            "Control this device"
        } else {
            "Leave this device alone"
        };
        entries.push((Entry::new(leave).disabled(self.is_busy(f.id()), "").line(), 3));
        let (shown, what): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        match w::menu(ui, id, &f.name, place, 0.0, &shown).map(|i| what[i]) {
            Some(0) => self.go = Some(Page::Leds(f.id().clone())),
            Some(1) => self.asking_to_save = Some(f.id().clone()),
            Some(2) => self.start(f.id(), Task::Release),
            Some(_) => {
                if !alone {
                    // it stays where it is until the panel is opened again
                    self.stay.insert(f.id().clone());
                    if self.chosen.as_ref() == Some(f.id()) {
                        self.choose(None);
                    }
                }
                self.start(f.id(), Task::Leave(!alone));
            }
            None => {}
        }
    }

    /// Below the list: the devices CaseControl leaves alone and those that did not start, folded.
    fn the_rest(&mut self, ui: &mut Ui, left: &[Facts]) {
        let list = self.devices.clone();
        let (alone, failed) = (left.len(), list.failures.len());
        let mut parts = Vec::new();
        if alone > 0 {
            parts.push(format!("{alone} left alone"));
        }
        if failed > 0 {
            parts.push(format!("{failed} not started"));
        }
        if parts.is_empty() {
            return;
        }
        let text = parts.join(", ");
        let id = ui.id("the rest");
        if ui.clicked(id) {
            self.unfolded = !self.unfolded;
        }
        let color = if ui.hovered(id) {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        let style = Style::row()
            .h(28.0)
            .gap(6.0)
            .pad2(OUT, 0.0)
            .radius(7.0)
            .click()
            .focus();
        let access = Access::new(Role::Button, text.as_str()).expanded(self.unfolded);
        ui.told(id, style, access, |ui| {
            ui.text(&text, SM, color);
            let icon = if self.unfolded {
                &icons::CHEVRON_UP
            } else {
                &icons::CHEVRON_DOWN
            };
            ui.icon(icon, ICON_SM, theme::TEXT_MUTED);
        });
        if !self.unfolded {
            return;
        }
        for f in left {
            self.device_row(ui, f);
        }
        for (i, f) in list.failures.iter().enumerate() {
            let style = Style::row().min_h(ROW).gap(10.0).pad2(OUT, 4.0);
            let access = Access::new(Role::ListItem, family_label(&f.family));
            ui.told(ui.id(("failed", i)), style, access, |ui| {
                ui.icon(&icons::TRIANGLE_ALERT, 17.0, theme::TEXT_MUTED);
                ui.text(family_label(&f.family), MD, theme::TEXT_MUTED);
                ui.spring();
                ui.text_cut(&model::error_label(&f.error), SM, theme::TEXT_MUTED);
            });
        }
    }

    fn release_all(&mut self) {
        self.remember(true);
        self.core.job(
            "cc-release",
            |core| commands::release_all(&core.state),
            |app, done| {
                app.error = match done {
                    Ok(report) if report.failed.is_empty() => None,
                    Ok(report) => {
                        let failed: Vec<_> = (report.failed.iter())
                            .map(|f| format!("{}: {}", app.name_of(&f.id), f.error))
                            .collect();
                        Some(format!(
                            "Some devices could not be released. {}",
                            failed.join("; ")
                        ))
                    }
                    Err(err) => Some(err),
                };
                app.read_devices();
            },
        );
    }

    /// The questions about a device.
    pub(super) fn device_dialogs(&mut self, ui: &mut Ui) {
        let Some(id) = self.asking_to_save.clone() else {
            return;
        };
        let text = [
            "This writes what the device shows now into its memory, so that it lights up like that on its own, even \
             without CaseControl. Different colours in one zone become one.",
            "Flash memory wears with every write. Save only a setup you want to keep.",
        ];
        match w::confirm(
            ui,
            "Save to device?",
            &text,
            "Save to device",
            true,
            self.is_busy(&id),
        ) {
            Some(true) => self.start(&id, Task::Save),
            Some(false) => self.asking_to_save = None,
            None => {}
        }
    }

    // ---- nothing to show --------------------------------------------------------------------------------------------

    fn nothing(&mut self, ui: &mut Ui, left: &[Facts]) {
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(300);
        if self.devices.engine_error.is_some() {
            return;
        }
        if !self.found {
            // the first look usually takes less long than it takes to read this
            let since = self.since + PATIENCE;
            if ui.now() < since {
                ui.wake_at(since);
            } else {
                ui.text("Looking for devices…", MD, theme::TEXT_MUTED);
            }
            return;
        }
        if !left.is_empty() {
            let text = "CaseControl leaves all devices alone. Turn one on below to control it.";
            return ui.text_wrap(text, MD, theme::TEXT_MUTED);
        }
        w::empty_state(ui, "No devices found", |ui| {
            let text = "Other lighting software can hold a device so that CaseControl cannot reach it. Close it and \
                        look again.";
            ui.text_wrap(text, MD, theme::TEXT_MUTED);
            self.look_again(ui);
        });
    }

    pub(super) fn look_again(&mut self, ui: &mut Ui) {
        let label = if self.scanning { "Looking…" } else { "Look again" };
        ui.boxed(Style::row(), |ui| {
            let button = Button::new(label).key(ui.id("look again")).small();
            if button.disabled(self.scanning || !self.found).show(ui) {
                self.rescan();
            }
        });
    }

    /// Looks for devices again. The list is out of order meanwhile.
    pub(super) fn rescan(&mut self) {
        if self.scanning || !self.found {
            return;
        }
        self.scanning = true;
        self.error = None;
        self.core.job(
            "cc-rescan",
            |core| commands::rescan(&core.state),
            |app, ()| {
                app.scanning = false;
                app.forget_changes();
                app.read_devices();
            },
        );
    }

    // ---- the foot ---------------------------------------------------------------------------------------------------

    /// The line at the bottom: programs that interfere, if there are any, and the settings.
    fn foot(&mut self, ui: &mut Ui) {
        foot(ui, |ui| {
            let hint = self.interfering();
            ui.boxed(Style::row().fill().min_w(0.0), |ui| {
                if let Some((text, color)) = &hint {
                    let id = ui.id("programs");
                    if ui.clicked(id) {
                        self.go = Some(Page::Programs);
                    }
                    let fill = if ui.hovered(id) {
                        theme::HOVER
                    } else {
                        Color::CLEAR
                    };
                    let style = Style::row()
                        .h(32.0)
                        .min_w(0.0)
                        .pad2(8.0, 0.0)
                        .radius(6.0)
                        .bg(fill);
                    let access = Access::new(Role::Button, text.as_str());
                    ui.told(id, style.click().focus(), access, |ui| {
                        ui.text_cut(text, MD, *color)
                    });
                }
            });
            let settings = IconButton::new("Settings", &icons::SETTINGS).size(36.0, 32.0);
            if settings.tooltip(Align::End).show(ui) {
                self.go = Some(Page::Settings);
            }
        });
    }

    pub(super) fn choose(&mut self, device: Option<DeviceId>) {
        if self.chosen != device {
            self.chosen = device;
            self.effect.color = 0;
        }
    }

    /// The keys of this view: a digit makes the profile with that number active.
    pub(super) fn home_keys(&mut self, ui: &mut Ui) {
        let mut number = None;
        ui.any_key(|k, _| {
            if let Key::Digit(n) = k {
                number = Some(n);
            }
            number.is_some()
        });
        if let Some(n) = number {
            self.switch_to_number(n);
        }
    }
}

/// Why a device is out of order.
struct DeviceFault<'a> {
    error: &'a str,
}

fn fault(f: &Facts) -> Option<DeviceFault<'_>> {
    match &f.view.status {
        cc_engine::DeviceStatus::Faulted { error } => Some(DeviceFault { error }),
        _ => None,
    }
}

/// The look of a row of the list.
fn row(ui: &Ui, id: Id, chosen: bool) -> Style {
    let fill = if chosen {
        theme::ROW_CHOSEN
    } else if ui.hovered(id) {
        theme::ROW_HOVER
    } else {
        Color::CLEAR
    };
    Style::row()
        .h(ROW)
        .rigid()
        .gap(10.0)
        .pad2(OUT, 0.0)
        .radius(7.0)
        .bg(fill)
        .hit()
}

/// The icon and name at the left of a row.
fn label(ui: &mut Ui, icon: &'static Icon, name: &str, fade: f32) {
    ui.boxed(Style::row().fill().min_w(0.0).gap(10.0).fade(fade), |ui| {
        ui.icon(icon, 17.0, theme::TEXT_MUTED);
        ui.text_cut(name, MD, theme::TEXT);
    });
}

/// What a device shows, at the right of its row: a band in the colours of its zones, or the name of its effect.
fn shown(ui: &mut Ui, f: &Facts, level: f32) {
    let place = Style::row().w(BAND.0).rigid().gap(6.0).justify(Justify::End);
    let (name, colors) = match f.effect() {
        Some((mode, _)) if model::is_off(mode) => (String::new(), Vec::new()),
        Some((mode, _)) => (mode.name.clone(), f.shown()),
        None if f.status == Status::Released => {
            let own = model::own_mode(&f.view).map(|m| m.name.clone());
            (own.unwrap_or_else(|| "Own lighting".to_owned()), Vec::new())
        }
        None => {
            let live = f.live(ui.now()).unwrap_or_default();
            if f.plays().is_some() && level > 0.0 {
                ui.wake_at(ui.now() + PICTURE);
            }
            let bands = bands(f, &live, level);
            let gaps = 2.0 * bands.len().saturating_sub(1) as f32;
            let shares: f32 = bands.iter().map(|b| b.0).sum();
            let mut x = 0.0;
            let mut shapes = Vec::new();
            for (share, colors) in bands {
                let w = (BAND.0 - gaps) * share / shares;
                shapes.push(Draw::Band(Rect::new(x, 0.0, w, BAND.1), 3.0, colors, false));
                x += w + 2.0;
            }
            return ui.draw(Id::NONE, Style::row().size(BAND.0, BAND.1).rigid(), None, shapes);
        }
    };
    ui.boxed(place, |ui| {
        for c in colors.iter().take(3) {
            let dot = Style::row().size(8.0, 8.0).rigid().radius(ROUND).bg(paint(*c));
            ui.boxed(dot, |_| {});
        }
        ui.text_in(
            Id::NONE,
            Style::row().min_w(0.0),
            &name,
            SM,
            Wrap::Ellipsis,
            theme::TEXT_MUTED,
        );
    });
}

/// The bar at the bottom of a view.
pub fn foot(ui: &mut Ui, f: impl FnOnce(&mut Ui)) {
    let outer = Style::col().rigid().pads(OUT, 0.0, OUT, 0.0);
    ui.boxed(outer, |ui| {
        let bar = Style::row()
            .gap(4.0)
            .line_top(theme::BORDER)
            .pads(0.0, 6.0, 0.0, 7.0);
        ui.boxed(bar, f);
    });
}

#[cfg(test)]
mod tests {
    use cc_core::DeviceKind;
    use cc_engine::DeviceView;
    use cc_ui::stage::Stage;

    use super::*;

    const RED: Rgb = Rgb::new(0xFF, 0, 0);

    fn stage() -> Stage<App> {
        let app = super::super::tests::app();
        Stage::new(app, crate::WINDOW.width, crate::WINDOW.most, 1.0)
    }

    fn device(s: &Stage<App>, kind: DeviceKind) -> DeviceView {
        let all = s.app.core.state.engine().expect("the engine").devices();
        let one = all.into_iter().find(|d| d.description.info.kind == kind);
        one.expect("a sample device")
    }

    #[test]
    fn a_colour_goes_to_everything_and_can_be_taken_back() {
        let mut s = stage();
        let before = device(&s, DeviceKind::Keyboard).colors;
        s.click("Red");
        for kind in [DeviceKind::Motherboard, DeviceKind::Keyboard, DeviceKind::Speaker] {
            assert!(device(&s, kind).colors.iter().all(|c| *c == RED), "{kind:?}");
        }
        let gpu = device(&s, DeviceKind::Gpu).colors;
        assert_eq!(gpu, [Rgb::white_level(60); 2], "white lamps have no colour");
        s.click("Undo");
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, before);
        assert!(!s.has("Undo"));

        // one device alone
        s.click("Mouse").click("Red");
        assert_eq!(device(&s, DeviceKind::Mouse).colors, [RED; 2]);
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, before);
    }

    #[test]
    fn the_light_goes_off_and_on_again_and_the_colours_stay() {
        let mut s = stage();
        let colors = device(&s, DeviceKind::Keyboard).colors;
        s.click("Keyboard").click("Brightness");
        let half = device(&s, DeviceKind::Keyboard).brightness;
        assert!((45..=55).contains(&half), "{half}");
        s.click("Keyboard on");
        assert_eq!(device(&s, DeviceKind::Keyboard).brightness, 0);
        s.click("Keyboard on");
        assert_eq!(device(&s, DeviceKind::Keyboard).brightness, half);
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, colors);

        s.click("Everything").click("Off");
        assert_eq!(s.app.master(), 0);
        assert_eq!(
            device(&s, DeviceKind::Keyboard).colors,
            colors,
            "black is only dark here"
        );
        s.click("Everything on");
        assert_eq!(s.app.master(), 100);
        // a picked colour is to be seen
        s.click("Everything on").click("Red");
        assert_eq!(s.app.master(), 100);
    }

    #[test]
    fn every_change_of_the_light_can_be_taken_back_one_by_one() {
        let mut s = stage();
        let colors = device(&s, DeviceKind::Keyboard).colors;
        // a colour, then darker: the first step back is only the brightness
        s.click("Keyboard").click("Red").click("Brightness");
        assert!(device(&s, DeviceKind::Keyboard).brightness < 60);
        s.click("Undo");
        let keyboard = device(&s, DeviceKind::Keyboard);
        assert_eq!((keyboard.brightness, keyboard.colors), (100, vec![RED; 67]));
        s.click("Undo");
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, colors);
        assert!(!s.has("Undo"));

        // everything at once, also when a colour turned the light on again
        s.click("Everything").click("Brightness");
        let dim = s.app.master();
        s.click("Everything on");
        assert_eq!(s.app.master(), 0);
        s.click("Red");
        assert_eq!(s.app.master(), dim);
        s.click("Undo");
        assert_eq!(s.app.master(), 0);
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, colors);
        s.click("Undo").click("Undo");
        assert_eq!(s.app.master(), 100);
        assert_eq!(
            s.app.core.state.settings().master_brightness,
            100,
            "saved as well"
        );
        assert!(!s.has("Undo"));

        // a drag is one change
        let bar = s.place("Brightness").expect("the bar");
        let at = |k: f32| (bar.x + bar.w * k, bar.y + bar.h / 2.0);
        s.drag(at(0.9), at(0.2), cc_ui::ui::Mods::default());
        assert!(s.app.master() < 30);
        s.click("Undo");
        assert_eq!(s.app.master(), 100);
        assert!(!s.has("Undo"));

        // letting go of a device too
        let mouse = |s: &Stage<App>| {
            let all = s.app.all_facts();
            let one = all.iter().find(|f| f.desc().info.kind == DeviceKind::Mouse);
            one.expect("the mouse").status
        };
        s.right_click("Mouse").click("Release until the next change");
        assert_eq!(mouse(&s), Status::Released);
        s.click("Undo");
        assert_eq!(mouse(&s), Status::Active);
    }

    #[test]
    fn a_device_that_was_never_set_goes_back_to_its_own_light() {
        let mut s = stage();
        let core = std::sync::Arc::clone(&s.app.core);
        let state = &core.state;
        commands::create_profile(state).expect("a new profile");
        commands::release_all(state).expect("released");
        let engine = state.engine().expect("the engine");
        engine.apply_replacing(&std::collections::BTreeMap::new());
        s.app.read_profiles();
        s.app.read_devices();
        s.refresh();
        assert_eq!(device(&s, DeviceKind::Speaker).setting, None);
        s.click("Red");
        assert_eq!(device(&s, DeviceKind::Speaker).colors, [RED; 4]);
        s.click("Undo");
        let speakers = device(&s, DeviceKind::Speaker);
        assert_eq!(speakers.status, cc_engine::DeviceStatus::Released);
        assert_eq!(speakers.setting, None);
        // and the profile does not keep the red either
        state.flush_profile();
        let active = s.app.profiles.active.clone().expect("a profile");
        let kept = state
            .storage()
            .expect("storage")
            .profiles
            .load(&active)
            .expect("it is there");
        assert!(!kept.devices.contains_key(&speakers.description.info.id));
    }

    #[test]
    fn a_black_device_is_off_and_gets_a_colour_when_it_is_turned_on() {
        let mut s = stage();
        s.click("Focus");
        let is_on = |s: &Stage<App>| {
            let all = s.app.all_facts();
            let one = all.iter().find(|f| f.desc().info.kind == DeviceKind::Speaker);
            one.expect("the speakers").is_on()
        };
        assert!(!is_on(&s), "this profile has it black");
        s.click("Speakers on");
        assert!(is_on(&s));
        let color = s.app.core.state.settings().default_color;
        assert_eq!(device(&s, DeviceKind::Speaker).colors, [color; 4]);
    }

    #[test]
    fn the_bar_says_how_bright_white_lamps_are() {
        let mut s = stage();
        s.click("Graphics card");
        assert!(s.has("White only") && s.has("60") && !s.has("Hex"));
        s.click("Brightness");
        let gpu = device(&s, DeviceKind::Gpu);
        assert_eq!(gpu.colors, [Rgb::WHITE; 2], "the bar alone says it now");
        assert!((45..=55).contains(&gpu.brightness), "{}", gpu.brightness);
        assert!(s.has(&gpu.brightness.to_string()));
    }

    fn effect(s: &Stage<App>, kind: DeviceKind) -> Option<Effect> {
        device(s, kind).play.map(|p| p.effect().clone())
    }

    #[test]
    fn an_effect_is_the_same_on_everything() {
        let mut s = stage();
        let kinds = [
            DeviceKind::Motherboard,
            DeviceKind::Keyboard,
            DeviceKind::Mouse,
            DeviceKind::Speaker,
            DeviceKind::Gpu,
        ];
        let before = device(&s, DeviceKind::Keyboard).colors;
        s.click("Red").click("Effect").click("Breathing");
        for kind in kinds {
            let effect = effect(&s, kind).unwrap_or_else(|| panic!("{kind:?} has it"));
            assert_eq!((effect.kind, effect.colors), (EffectKind::Breathing, vec![RED]));
        }
        assert!(!s.has("Direction") && !s.has("Runs over"));
        s.click("Speed")
            .key(Key::End)
            .click("Depth")
            .key(Key::Home)
            .click("Green");
        for kind in kinds {
            let effect = effect(&s, kind).expect("still");
            assert_eq!((effect.speed, effect.size), (100, 0), "{kind:?}");
            assert_eq!(effect.colors, [Rgb::new(0, 0xFF, 0)]);
        }
        // the panel asks for the next picture by itself, and only then
        assert!(s.ui.next_wake().is_some());

        s.click("Effect").click("Wave");
        s.click("Palette")
            .click("Sunset")
            .click("Out")
            .click("Each device");
        let wave = effect(&s, DeviceKind::Mouse).expect("a wave");
        assert_eq!(
            (wave.palette(), wave.way, wave.across),
            (Some("Sunset"), cc_core::Way::Out, false)
        );
        // the disc changes the chosen colour of it
        s.click("Colour 2").click("Red");
        let wave = effect(&s, DeviceKind::Mouse).expect("a wave");
        assert_eq!(
            (wave.colors.len(), wave.colors[1], wave.palette()),
            (4, RED, None)
        );

        // still again, in the colours from before
        s.click("Effect").click("Solid");
        assert!(!s.has("Speed"));
        for _ in 0..12 {
            if s.has("Undo") {
                s.click("Undo");
            }
        }
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, before);
        assert!(kinds.iter().all(|k| effect(&s, *k).is_none()));
    }

    #[test]
    fn one_device_has_its_own_effects_too() {
        let mut s = stage();
        s.click("Mainboard").click("Effect");
        assert!(s.has("Built into the device"));
        s.key(Key::Escape).click("Effect").click("Comet");
        assert!(effect(&s, DeviceKind::Motherboard).is_some_and(|e| !e.across));
        assert!(effect(&s, DeviceKind::Keyboard).is_none());
        s.click("Everything");
        assert!(s.has("Mixed"));
        // one colour for all: the comet takes it, the rest is still
        s.click("Red");
        assert_eq!(device(&s, DeviceKind::Keyboard).colors, vec![RED; 67]);
        // white lamps show no colours
        s.click("Graphics card").click("Effect");
        assert!(s.has("Fire") && !s.has("Wave") && !s.has("Colour cycle"));
        s.click("Fire");
        assert!(s.has("Flicker") && !s.has("Palette"));
    }
}
