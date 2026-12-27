//! What follows from a device for one pass of the panel: whether its light is on, what it shows, and what it shows with
//! another colour. What was asked for counts before what the device has (see [`super::changes`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use cc_core::{
    DeviceDescription, DeviceId, DeviceKind, Effect, Mode, ModeCaps, ModeState, Play, Rgb, ZoneKind,
};
use cc_engine::DeviceView;

use super::App;
use super::changes::Wish;
use super::color::distinct;
use super::model::{self, Status};
use super::select::Selection;

/// What a device shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Look {
    /// Still colours.
    Solid,
    /// An effect CaseControl calculates (ADR 0001 #52).
    Plays(Arc<Play>),
    /// One of its built-in effects.
    Effect(ModeState),
    /// Its own light: CaseControl let go of it.
    Own,
}

/// What can get a colour of its own on a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    Led,
    /// Its modes show one colour per zone.
    Zone,
}

/// See the module's description.
#[derive(Debug)]
pub struct Facts {
    pub view: DeviceView,
    /// What the panel calls it.
    pub name: String,
    pub status: Status,
    pub look: Look,
    /// The colour of every LED: what is asked for, else what the engine has. An effect without such colours leaves
    /// them as they were.
    pub colors: Vec<Rgb>,
    /// What every LED shows, as far as that is known.
    pub seen: Option<Vec<Rgb>>,
    /// The hardware mode it is in or is asked for.
    mode: Option<u32>,
    /// Something is asked for that the device does not have yet.
    asked: bool,
    /// Zones whose light is off.
    pub dark_zones: BTreeSet<usize>,
    /// Their LEDs.
    pub dark: Selection,
    /// LEDs that are only white.
    pub fixed: Selection,
    /// The device has no other LEDs.
    pub only_fixed: bool,
}

impl Facts {
    pub fn id(&self) -> &DeviceId {
        &self.view.description.info.id
    }

    pub fn desc(&self) -> &DeviceDescription {
        &self.view.description
    }

    /// Nothing can be changed about it now.
    pub fn locked(&self) -> bool {
        matches!(self.status, Status::Hidden | Status::Faulted)
    }

    /// The effect of CaseControl it shows.
    pub fn plays(&self) -> Option<&Effect> {
        match &self.look {
            Look::Plays(play) => Some(play.effect()),
            _ => None,
        }
    }

    /// Whether it can show the effects of CaseControl.
    pub fn can_play(&self) -> bool {
        self.desc().direct_mode.is_some()
    }

    /// The colours of its LEDs at `now`, as far as they are known: those of an effect of CaseControl move.
    pub fn live(&self, now: Instant) -> Option<Vec<Rgb>> {
        match &self.look {
            Look::Plays(play) => Some(play.colors(now, 1.0)),
            _ => self.seen.clone(),
        }
    }

    /// The built-in effect it shows.
    pub fn effect(&self) -> Option<(&Mode, &ModeState)> {
        let Look::Effect(state) = &self.look else {
            return None;
        };
        Some((self.desc().mode(state.mode)?, state))
    }

    /// Whether CaseControl lights it.
    pub fn is_on(&self) -> bool {
        self.status == Status::Active && self.view.brightness > 0 && !self.is_dark()
    }

    /// Whether it shows nothing at any brightness: an effect that only turns the light off, or black.
    pub fn is_dark(&self) -> bool {
        let mut lit = (0..self.desc().led_count())
            .filter(|i| !self.dark.contains(i))
            .peekable();
        let black = |i: usize| self.seen.as_ref().is_some_and(|s| s.get(i) == Some(&Rgb::BLACK));
        self.effect().is_some_and(|(mode, _)| model::is_off(mode)) || (lit.peek().is_some() && lit.all(black))
    }

    /// The LEDs whose light is on and that take a colour, or all that are only white if there are no others.
    pub fn scope(&self) -> Selection {
        (0..self.desc().led_count())
            .filter(|i| !self.dark.contains(i) && (self.only_fixed || !self.fixed.contains(i)))
            .collect()
    }

    /// The different colours it shows, as far as they are known.
    pub fn shown(&self) -> Vec<Rgb> {
        match (&self.look, &self.seen) {
            (Look::Own, _) => Vec::new(),
            (Look::Plays(play), _) => distinct(play.effect().colors.iter().copied()),
            (_, Some(seen)) => distinct(self.scope().iter().filter_map(|i| seen.get(*i).copied())),
            (Look::Effect(state), _) => distinct(state.colors.iter().copied()),
            _ => Vec::new(),
        }
    }

    /// What can be picked to get a colour of its own, if there is more than one of it.
    pub fn grain(&self) -> Option<Grain> {
        let zones = self.desc().zones.iter().enumerate();
        let lit = zones.filter(|(i, z)| z.len > 0 && !self.dark_zones.contains(i));
        let zone = (lit.clone().count() > 1).then_some(Grain::Zone);
        let lamps = lit.map(|(_, z)| &z.kind).all(|k| matches!(k, ZoneKind::Single));
        match self.effect() {
            _ if self.locked() || self.plays().is_some() => None,
            Some((mode, _)) => zone.filter(|_| model::per_led(mode)),
            None if self.desc().direct_mode.is_some() && !lamps => Some(Grain::Led),
            None if self.desc().direct_mode.is_some() => zone,
            None => zone.filter(|_| model::solid_mode(self.desc()).is_some_and(model::per_led)),
        }
    }

    // ---- what it would show -----------------------------------------------------------------------------------------

    /// The device with all of it in `color`: an effect that takes colours keeps running with it, everything else gives
    /// way to a still colour. Black is a colour here, not "off".
    pub fn recolored(&self, color: Rgb) -> Option<Wish> {
        if let Some((mode, state)) = self.effect()
            && model::takes_colors(mode)
            && !model::per_led(mode)
        {
            let mut state = state.clone();
            state.colors.resize(state.colors.len().max(1), color);
            state.colors.fill(color);
            return Some(Wish::Mode(state));
        }
        if let Some(effect) = self.plays()
            && effect.colors.len() == 1
        {
            return Some(Wish::Effect(Effect {
                colors: vec![color],
                ..effect.clone()
            }));
        }
        self.with(self.painted(color))
    }

    /// The device with these colours on its LEDs: still, or in an effect that takes them.
    pub fn with(&self, colors: Vec<Rgb>) -> Option<Wish> {
        match self.effect() {
            Some((mode, state)) if model::per_led(mode) => Some(Wish::Mode(ModeState {
                colors,
                ..state.clone()
            })),
            _ => self.still(colors),
        }
    }

    /// The device still, in the colours it had or in the one its effect was given since.
    pub fn stilled(&self) -> Option<Wish> {
        if let Some((_, state)) = self.effect()
            && let Some(first) = state.colors.first()
            && !self.colors.contains(first)
        {
            return self.still(self.painted(*first));
        }
        if let Some([only]) = self.plays().map(|e| e.colors.as_slice())
            && !self.colors.contains(only)
        {
            return self.still(self.painted(*only));
        }
        // a device that was never set does not look off
        if self.colors.iter().all(|c| *c == Rgb::BLACK) {
            return self.lit(Rgb::WHITE);
        }
        self.still(self.colors.clone())
    }

    /// The device still and all of it in `color`.
    pub fn lit(&self, color: Rgb) -> Option<Wish> {
        self.still(self.painted(color))
    }

    fn still(&self, colors: Vec<Rgb>) -> Option<Wish> {
        let desc = self.desc();
        if desc.direct_mode.is_some() {
            return Some(Wish::Colors(colors));
        }
        let first = colors.iter().copied().find(|c| *c != Rgb::BLACK);
        let seed = [first.unwrap_or(Rgb::BLACK)];
        let mode = model::solid_mode(desc)?;
        Some(Wish::Mode(model::default_state(mode, &colors, &seed)))
    }

    /// The colours of its LEDs with `color` on all of them. Those of a zone that is off stay off, and another colour
    /// says nothing about how bright a white lamp is.
    fn painted(&self, color: Rgb) -> Vec<Rgb> {
        let paint = |(i, now): (usize, &Rgb)| {
            if self.dark.contains(&i) {
                Rgb::BLACK
            } else if self.fixed.contains(&i) && !matches!(color, Rgb::WHITE | Rgb::BLACK) {
                if *now == Rgb::BLACK { Rgb::WHITE } else { *now }
            } else {
                color
            }
        };
        self.colors.iter().enumerate().map(paint).collect()
    }

    // ---- brightness -------------------------------------------------------------------------------------------------

    /// How bright the device is, in percent. Lamps that are only white have no colour, only a level; if a device has no
    /// others, that is a part of its brightness.
    pub fn percent(&self) -> u8 {
        let bar = u16::from(self.view.brightness);
        let top = self.white_level().map_or(255, u16::from);
        u8::try_from((bar * top + 127) / 255).unwrap_or(100)
    }

    /// The level of the brightest lamp of a device that is only white.
    fn white_level(&self) -> Option<u8> {
        let still = self.only_fixed && self.look == Look::Solid;
        still.then(|| self.colors.iter().map(|c| c.intensity()).max().unwrap_or(0))
    }

    /// The same device with its brightest lamp at its full level, so that the brightness alone says how bright it is.
    pub fn levelled(&self) -> Option<Wish> {
        let top = u16::from(self.white_level().filter(|l| *l < 255)?);
        if top == 0 {
            return self.lit(Rgb::WHITE);
        }
        let up = |c: &Rgb| {
            let v = (u16::from(c.intensity()) * 255 + top / 2) / top;
            let v = u8::try_from(v).unwrap_or(255);
            Rgb::new(v, v, v)
        };
        self.still(self.colors.iter().map(up).collect())
    }

    /// It shows still colours with a mode of its own that cannot be dimmed, though it takes them directly as well.
    pub fn dims_only_directly(&self) -> bool {
        self.look == Look::Solid && self.desc().direct_mode.is_some() && self.undimmable()
    }

    fn undimmable(&self) -> bool {
        let mode = self.mode.and_then(|id| self.desc().mode(id));
        mode.is_some_and(|m| !model::is_off(m) && !m.caps.contains(ModeCaps::BRIGHTNESS))
    }

    /// Why its brightness cannot be changed now; empty if it can.
    pub fn fixed_brightness(&self) -> &'static str {
        if self.undimmable() && !self.dims_only_directly() {
            match self.look {
                Look::Effect(_) => "This effect has no brightness.",
                _ => "The brightness of this device cannot be changed.",
            }
        } else if !self.asked && self.view.takeover.is_none() {
            "Pick a colour first."
        } else {
            ""
        }
    }
}

impl App {
    /// Every device, in the usual order: the inside of the computer first, then what stands on the desk.
    pub(super) fn all_facts(&self) -> Vec<Facts> {
        let mut views: Vec<_> = self.devices.devices.iter().collect();
        views.sort_by_key(|v| v.description.info.kind as usize);
        let mut kinds = BTreeMap::<usize, usize>::new();
        for v in &views {
            *kinds.entry(v.description.info.kind as usize).or_default() += 1;
        }
        // one keyboard is "Keyboard"; two of them need their own names
        let name = |v: &DeviceView| {
            let info = &v.description.info;
            if kinds[&(info.kind as usize)] > 1 || info.kind == DeviceKind::Unknown {
                info.name.clone()
            } else {
                model::kind_label(info.kind)
            }
        };
        views.iter().map(|v| self.facts_of(v, name(v))).collect()
    }

    fn facts_of(&self, view: &DeviceView, name: String) -> Facts {
        let desc = &view.description;
        let id = &desc.info.id;
        let hidden = self.devices.hidden.get(id);
        let dark_zones = model::zones_named(desc, hidden.map_or(&[], |h| &h.zones));
        let status = if self.is_hidden(id) {
            Status::Hidden
        } else {
            Status::of(view)
        };
        let wish = self.line(id).and_then(|l| l.wish.as_ref());
        let own = wish.is_none() && matches!(status, Status::Released | Status::Hidden);
        let state = match wish {
            Some(Wish::Mode(state)) => Some(state),
            Some(Wish::Colors(_) | Wish::Effect(_)) => None,
            None => model::set_mode(view),
        };
        let mode = state.and_then(|s| Some((desc.mode(s.mode)?, s)));
        let colors = match (wish, mode) {
            (Some(Wish::Colors(colors)), _) => colors.clone(),
            (_, Some((m, s))) if model::per_led(m) => s.colors.clone(),
            (_, Some((m, s))) if model::is_still(m) => {
                vec![s.colors.first().copied().unwrap_or(Rgb::BLACK); desc.led_count()]
            }
            _ => view.colors.clone(),
        };
        let look = match (mode, &view.play) {
            _ if own => Look::Own,
            (Some((m, s)), _) if !model::is_still(m) => Look::Effect(s.clone()),
            (None, Some(play)) if wish.is_none() => Look::Plays(Arc::clone(play)),
            _ => Look::Solid,
        };
        let seen = match (&look, mode) {
            (Look::Own, _) => model::shown_colors(view).map(<[Rgb]>::to_vec),
            (_, Some((m, _))) if model::per_led(m) => Some(model::by_zone(desc, &colors)),
            (Look::Effect(_) | Look::Plays(_), _) => None,
            _ => Some(colors.clone()),
        };
        let mut lit = desc.zones.iter().filter(|z| z.len > 0).peekable();
        Facts {
            name,
            status,
            look,
            colors,
            seen,
            mode: mode.map(|(m, _)| m.id).filter(|_| !own),
            asked: wish.is_some(),
            dark: model::leds_of(desc, |z| dark_zones.contains(&z)),
            fixed: model::leds_of(desc, |z| desc.zones[z].brightness_only),
            only_fixed: lit.peek().is_some() && lit.all(|z| z.brightness_only),
            dark_zones,
            view: view.clone(),
        }
    }
}
