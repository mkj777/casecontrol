//! The profiles as tiles in their colours (ADR 0001 #40, #50). One profile is always active and takes every change, so
//! there is nothing to save: a click switches, and the menu of a tile renames, duplicates and deletes.

use std::collections::BTreeMap;
use std::rc::Rc;

use cc_config::DeviceSetting;
use cc_core::Rgb;
use cc_ui::field::FieldLook;
use cc_ui::geom::{Color, Rect};
use cc_ui::icons;
use cc_ui::style::{Align, Style};
use cc_ui::text::Wrap;
use cc_ui::theme::{self, MD, RADIUS, SM};
use cc_ui::ui::{Access, Draw, Id, Key, Place, Role, Ui};
use cc_ui::widgets::{self as w, Button, Entry, IconButton, Tone};

use super::App;
use super::color::{Hsv, lamp};
use super::facts::{Facts, Look};
use super::model;
use crate::commands;
use crate::profiles::same_name;
use crate::state::AppState;

/// Longest name of a profile in characters.
const NAME_MAX: usize = 64;
/// Tiles next to each other, at most.
const PER_ROW: usize = 4;
/// Height of the colours of a tile.
const SHADE: f32 = 28.0;
const GAP: f32 = 8.0;
/// How many colours a tile shows, at most, and how many degrees apart hues still count as one.
const COLORS: usize = 5;
const SIMILAR: f32 = 24.0;
/// What stands for effects that bring colours of their own, if a profile has nothing else.
const HUES: [u32; 3] = [0xFF_3B30, 0x34_C759, 0x0A_84FF];

/// A dialog about a profile.
#[derive(Debug)]
enum Asking {
    Rename { from: String, to: String },
    Delete(String),
}

/// The state of the tiles and their dialogs.
#[derive(Debug, Default)]
pub struct Tiles {
    /// A change is being made.
    busy: bool,
    asking: Option<Asking>,
    /// Why renaming failed; the dialog stays open with it.
    rename_error: Option<String>,
    /// The colours of the profiles that are not active, read when they are first shown.
    colors: BTreeMap<String, Rc<[Color]>>,
}

impl Tiles {
    /// Closes the dialog about a profile.
    pub fn stop_asking(&mut self) {
        self.asking = None;
    }
}

/// Switches to profile `name`. Waits for the devices.
pub fn switch_to(state: &AppState, name: &str) -> Result<(), String> {
    let report = commands::apply_profile(state, name)?;
    commands::all_applied(state, &report)
}

/// The colours of a tile from those of its devices: one for every group of similar ones, in the order of their hues, so
/// that they run into each other without mud between them, and white last.
fn few(all: &[Rgb]) -> Rc<[Color]> {
    let mut colored: Vec<(f32, Rgb)> = Vec::new();
    let mut white = Vec::new();
    for c in all.iter().filter(|c| **c != Rgb::BLACK) {
        let hsv = Hsv::from(*c);
        if hsv.s < 0.15 {
            white.push(*c);
        } else {
            colored.push((hsv.h, *c));
        }
    }
    colored.sort_by(|a, b| a.0.total_cmp(&b.0));
    // the hues are a circle: it is cut where nothing is
    let gap = |i: &usize| {
        let before = if *i == 0 { colored.len() } else { *i } - 1;
        (colored[*i].0 - colored[before].0).rem_euclid(360.0)
    };
    let cut = (0..colored.len()).max_by(|a, b| gap(a).total_cmp(&gap(b)));
    colored.rotate_left(cut.unwrap_or(0));
    let mut groups: Vec<Vec<(f32, Rgb)>> = Vec::new();
    for (h, c) in colored {
        match groups.last_mut() {
            Some(group) if (h - group[0].0).rem_euclid(360.0) < SIMILAR => group.push((h, c)),
            _ => groups.push(vec![(h, c)]),
        }
    }
    let middle = |group: &Vec<(f32, Rgb)>| group[group.len() / 2].1;
    let row: Vec<Rgb> = groups.iter().map(middle).chain(white.pop()).collect();
    if row.is_empty() {
        return [theme::TROUGH].into();
    }
    let n = row.len().min(COLORS);
    let some = (0..n).map(|i| row[(2 * i + 1) * row.len() / (2 * n)]);
    // not brighter than anything else in the panel
    some.map(|c| lamp(c, 1.0).mix(Color::rgb(0), 0.07)).collect()
}

/// The colours of LEDs at the beginning, in the middle and at the end.
fn some_of(colors: impl Iterator<Item = Rgb>) -> Vec<Rgb> {
    let lit: Vec<Rgb> = colors.filter(|c| *c != Rgb::BLACK).collect();
    let n = lit.len().min(3);
    (0..n).map(|i| lit[(2 * i + 1) * lit.len() / (2 * n)]).collect()
}

/// What stands for a device in a tile.
enum Stands {
    /// Some of its LEDs, or the colours of its effect.
    Colors(Vec<Rgb>),
    /// Its effect brings colours of its own.
    Moves,
}

fn of_device(setting: &DeviceSetting, facts: Option<&Facts>) -> Stands {
    match setting {
        DeviceSetting::Direct { colors } => Stands::Colors(some_of(colors.iter().copied())),
        DeviceSetting::Effect { effect, .. } => Stands::Colors(some_of(effect.colors.iter().copied())),
        DeviceSetting::Mode { state } if !state.colors.is_empty() => {
            Stands::Colors(some_of(state.colors.iter().copied()))
        }
        DeviceSetting::Mode { state } => {
            let mode = facts.and_then(|f| f.desc().mode(state.mode));
            if mode.is_some_and(model::is_off) {
                Stands::Colors(Vec::new())
            } else {
                Stands::Moves
            }
        }
    }
}

/// The colours of a tile for all devices of its profile.
fn tile_of(devices: impl Iterator<Item = Stands>) -> Rc<[Color]> {
    let (mut colors, mut moves) = (Vec::new(), false);
    for device in devices {
        match device {
            Stands::Colors(some) => colors.extend(some),
            Stands::Moves => moves = true,
        }
    }
    if colors.is_empty() && moves {
        colors = HUES.map(Rgb::from).to_vec();
    }
    few(&colors)
}

impl App {
    /// Changes something about the profiles and reads them again.
    fn change_profiles(&mut self, change: impl FnOnce(&AppState) -> Result<(), String> + Send + 'static) {
        self.tiles.busy = true;
        (self.error, self.notice) = (None, None);
        self.core.job(
            "cc-profile",
            move |core| change(&core.state),
            |app, done| {
                (app.tiles.busy, app.tiles.asking) = (false, None);
                app.error = done.err();
                app.forget_changes();
                app.read_profiles();
                app.read_devices();
            },
        );
    }

    /// Makes the profile number `n` active, counted from 1.
    pub(super) fn switch_to_number(&mut self, n: u8) {
        let i = usize::from(n).wrapping_sub(1);
        if let Some(name) = self.profiles.names.get(i).cloned() {
            self.switch_to(name);
        }
    }

    fn switch_to(&mut self, name: String) {
        let active = self
            .profiles
            .active
            .as_deref()
            .is_some_and(|a| same_name(a, &name));
        if !active && !self.tiles.busy && self.found {
            self.change_profiles(move |state| switch_to(state, &name));
        }
    }

    /// The profiles were read again: their colours are read when they are shown.
    pub(super) fn forget_tiles(&mut self) {
        self.tiles.colors.clear();
    }

    /// The colours of the profile `name`; those of the active one are what the devices show.
    fn tile_colors(&mut self, name: &str, active: bool, all: &[Facts]) -> Rc<[Color]> {
        // lamps that are only white would wash the colours out
        let counts = |f: &&Facts| !f.only_fixed || all.iter().all(|f| f.only_fixed);
        if active && !all.is_empty() {
            let shown = |f: &Facts| match (&f.look, &f.seen) {
                // the profile keeps what a device showed that CaseControl let go of
                (Look::Own, _) => match &f.view.setting {
                    Some(setting) => of_device(setting, Some(f)),
                    None => Stands::Colors(Vec::new()),
                },
                (Look::Plays(play), _) => Stands::Colors(some_of(play.effect().colors.iter().copied())),
                (Look::Effect(state), None) => {
                    of_device(&DeviceSetting::Mode { state: state.clone() }, Some(f))
                }
                (_, seen) => {
                    let seen = seen.as_deref().unwrap_or_default();
                    let scope = f.scope();
                    Stands::Colors(some_of(scope.iter().filter_map(|i| seen.get(*i).copied())))
                }
            };
            return tile_of(all.iter().filter(counts).map(shown));
        }
        if let Some(colors) = self.tiles.colors.get(name) {
            return colors.clone();
        }
        let stored = self
            .core
            .state
            .storage()
            .ok()
            .and_then(|s| s.profiles.load(name).ok());
        let devices = stored.map(|p| p.devices).unwrap_or_default();
        let known = all
            .iter()
            .filter(counts)
            .filter_map(|f| Some((devices.get(f.id())?, Some(f))));
        let colors = if all.is_empty() {
            tile_of(devices.values().map(|s| of_device(s, None)))
        } else {
            tile_of(known.map(|(s, f)| of_device(s, f)))
        };
        self.tiles.colors.insert(name.to_owned(), colors.clone());
        colors
    }

    pub(super) fn tiles(&mut self, ui: &mut Ui, width: f32, all: &[Facts]) {
        let names = self.profiles.names.clone();
        let active = self.profiles.active.clone();
        let is_active = |n: &str| active.as_deref().is_some_and(|a| same_name(a, n));
        let off = self.tiles.busy || !self.found || self.scanning;
        let add = theme::ICON_BUTTON + 2.0;
        let columns = names.len().clamp(1, PER_ROW) as f32;
        let tile = ((width - add - columns * GAP) / columns).floor();
        let access = Access::new(Role::Group, "Profiles");
        ui.told(Id::NONE, Style::col().gap(12.0), access, |ui| {
            let rows = names.chunks(PER_ROW).count().max(1);
            for row in 0..rows {
                ui.boxed(Style::row().align(Align::Start).gap(GAP), |ui| {
                    for name in names.iter().skip(row * PER_ROW).take(PER_ROW) {
                        self.tile(ui, tile, name, is_active(name), all, off);
                    }
                    if row + 1 == rows {
                        let new = IconButton::new("New profile", &icons::PLUS)
                            .size(add, SHADE)
                            .filled()
                            .disabled(off)
                            .tooltip(Align::End);
                        if new.show(ui) {
                            self.change_profiles(commands::create_profile);
                        }
                    }
                });
            }
        });
        self.profile_dialogs(ui, &names);
    }

    fn tile(&mut self, ui: &mut Ui, width: f32, name: &str, active: bool, all: &[Facts], off: bool) {
        let id = ui.id(("profile", name));
        let colors = self.tile_colors(name, active, all);
        if !off && ui.clicked(id) {
            if active {
                ui.open(id, None, true);
            } else {
                self.switch_to(name.to_owned());
            }
        }
        if let Some(at) = ui.menu_asked(id).filter(|_| !off) {
            ui.open(id, Some(at), true);
        }
        let hover = ui.hovered(id) && !off;
        let color = if active || hover {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        let mut style = Style::col().w(width).rigid().gap(5.0).radius(RADIUS[0]).hit();
        if !off {
            style = style.click().focus().menu();
        }
        let access = Access::new(Role::RadioButton, name).checked(active).disabled(off);
        ui.told(id, style, access, |ui| {
            let r = Rect::new(0.0, 0.0, width, SHADE);
            let mut shapes = vec![Draw::Band(r, 7.0, colors, true)];
            if active {
                let ring = Rect::new(-4.0, -4.0, width + 8.0, SHADE + 8.0);
                shapes.push(Draw::Shape(
                    ring,
                    11.0,
                    Color::CLEAR,
                    2.0,
                    Color::rgb(0xFF_FFFF),
                    false,
                ));
            }
            ui.draw(Id::NONE, Style::row().h(SHADE), None, shapes);
            ui.boxed(Style::row().center().gap(3.0), |ui| {
                ui.text_in(Id::NONE, Style::row().min_w(0.0), name, SM, Wrap::Ellipsis, color);
                if active {
                    ui.icon(&icons::CHEVRON_DOWN, 12.0, theme::TEXT_MUTED);
                }
            });
        });
        let last = self.profiles.names.len() <= 1;
        let entries = [
            Entry::new("Rename"),
            Entry::new("Duplicate"),
            Entry::new("Delete").disabled(last, "The last profile cannot be deleted."),
        ];
        match w::menu(ui, id, name, Place::Below(id, Align::Start, 4.0), 0.0, &entries) {
            Some(0) => {
                self.tiles.rename_error = None;
                self.tiles.asking = Some(Asking::Rename {
                    from: name.to_owned(),
                    to: name.to_owned(),
                });
            }
            Some(1) => {
                let of = name.to_owned();
                self.change_profiles(move |state| commands::duplicate_profile(state, &of));
            }
            Some(_) => self.tiles.asking = Some(Asking::Delete(name.to_owned())),
            None => {}
        }
    }

    fn profile_dialogs(&mut self, ui: &mut Ui, names: &[String]) {
        let mut tiles = std::mem::take(&mut self.tiles);
        let mut go = None;
        match &mut tiles.asking {
            Some(Asking::Rename { from, to }) => {
                match rename_dialog(ui, to, tiles.rename_error.as_deref(), tiles.busy) {
                    Some(true) if to.trim() == from.as_str() => tiles.asking = None,
                    Some(true) => go = Some((from.clone(), Some(to.trim().to_owned()))),
                    Some(false) => tiles.asking = None,
                    None => {}
                }
            }
            Some(Asking::Delete(name)) => {
                let active = self
                    .profiles
                    .active
                    .as_deref()
                    .is_some_and(|a| same_name(a, name));
                let next = names
                    .iter()
                    .find(|n| !same_name(n, name))
                    .map_or("", String::as_str);
                let mut text = format!("\"{name}\" will be deleted.");
                if active {
                    text += &format!(" CaseControl switches to \"{next}\".");
                }
                match w::confirm(ui, "Delete profile?", &[&text], "Delete", true, tiles.busy) {
                    Some(true) => go = Some((name.clone(), None)),
                    Some(false) => tiles.asking = None,
                    None => {}
                }
            }
            None => {}
        }
        self.tiles = tiles;
        match go {
            Some((from, Some(to))) => self.rename_profile(from, to),
            Some((name, None)) => self.change_profiles(move |state| commands::delete_profile(state, &name)),
            None => {}
        }
    }

    fn rename_profile(&mut self, from: String, to: String) {
        self.tiles.busy = true;
        self.tiles.rename_error = None;
        self.core.job(
            "cc-profile",
            move |core| commands::rename_profile(&core.state, &from, &to),
            |app, done| {
                app.tiles.busy = false;
                match done {
                    Ok(()) => app.tiles.asking = None,
                    Err(err) => app.tiles.rename_error = Some(err),
                }
                app.read_profiles();
            },
        );
    }
}

/// Asks for a new name in `to`. Returns whether to take it.
fn rename_dialog(ui: &mut Ui, to: &mut String, error: Option<&str>, busy: bool) -> Option<bool> {
    let ready = !busy && !to.trim().is_empty();
    let mut enter = false;
    let look = FieldLook {
        name: "Profile name",
        placeholder: "Profile name",
        w: w::dialog_width(ui),
        font: MD,
        small: false,
        max: NAME_MAX,
        invalid: error.is_some(),
        secret: false,
        disabled: false,
    };
    let body = |ui: &mut Ui| {
        let id = ui.id("Profile name");
        enter = ui.key(id, |k, _| k == Key::Enter).is_some();
        ui.text_field(id, to, look);
        if let Some(error) = error {
            w::notice(ui, Tone::Error, error, &[]);
        }
    };
    let (answer, dismissed) = w::dialog(ui, "Rename profile", Role::Dialog, busy, body, |ui| {
        let cancel = Button::new("Cancel").disabled(busy).show(ui);
        let rename = Button::new("Rename").primary().disabled(!ready).show(ui);
        (rename, cancel)
    });
    match answer {
        Some((true, _)) => Some(true),
        _ if enter && ready => Some(true),
        Some((_, true)) => Some(false),
        _ => dismissed.then_some(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_shows_a_few_colours_that_stand_for_all() {
        let (red, pink, blue) = (
            Rgb::new(0xFF, 0, 0),
            Rgb::new(0xFF, 0, 0x80),
            Rgb::new(0, 0, 0xFF),
        );
        let dim = |c| lamp(c, 1.0).mix(Color::rgb(0), 0.07);
        assert_eq!(*few(&[]), [theme::TROUGH]);
        assert_eq!(*few(&[Rgb::BLACK; 3]), [theme::TROUGH]);
        assert_eq!(*few(&[red; 40]), [dim(red)]);
        // blue, pink, red: the short way around the circle, white last
        let all = [red, Rgb::WHITE, blue, Rgb::BLACK, pink];
        assert_eq!(*few(&all), [dim(blue), dim(pink), dim(red), dim(Rgb::WHITE)]);
        // hues next to each other are one colour
        let near = [red, Rgb::new(0xFF, 0x20, 0), Rgb::new(0xFF, 0x40, 0)];
        assert_eq!(*few(&near), [dim(near[1])]);
        let round: Vec<_> = (0..12u8)
            .map(|i| {
                Hsv {
                    h: f32::from(i) * 30.0,
                    s: 1.0,
                    v: 1.0,
                }
                .into()
            })
            .collect();
        assert_eq!(few(&round).len(), COLORS);
        let effect = |colors| {
            let state = cc_core::ModeState {
                mode: 7,
                speed: None,
                brightness: None,
                direction: None,
                colors,
            };
            of_device(&DeviceSetting::Mode { state }, None)
        };
        let wave = || effect(Vec::new());
        assert_eq!(
            tile_of([wave()].into_iter()).len(),
            3,
            "an effect with colours of its own"
        );
        assert_eq!(
            *tile_of([wave(), effect(vec![blue; 40])].into_iter()),
            [dim(blue)]
        );
    }
}
