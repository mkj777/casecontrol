//! Effects CaseControl calculates itself (ADR 0001 #52): the same ones on every device that takes a colour per LED, in
//! step and with the same settings.
//!
//! An [`Effect`] is what the user chose. A [`Play`] is that effect on one device: where its LEDs are on the way the
//! effect runs, and since when it runs. Its picture is a function of the time alone, so every device and the preview on
//! screen show the same moment, and nothing has to be remembered between two pictures.
//!
//! Nothing here flashes: the fastest speed keeps every effect at three pulses of light a second or less.

use std::f64::consts::TAU;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::color::{Rgb, linear_to_srgb, srgb_to_linear};
use crate::device::{DeviceDescription, ZoneKind};

/// How many colours an effect can have.
pub const MAX_COLORS: usize = 6;

/// What the light does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectKind {
    /// All of it gets darker and brighter; with several colours each breath has the next one.
    Breathing,
    /// Two beats and a rest.
    Heartbeat,
    /// All of it goes through the colours.
    Cycle,
    /// The colours move along.
    Wave,
    /// Uneven bands of the colours that never repeat.
    Drift,
    /// Soft patches that come and go.
    Aurora,
    /// Swell in several layers, with foam on its peaks.
    Ocean,
    /// Single LEDs light up and fade.
    Twinkle,
    /// A head with a tail.
    Comet,
    /// A light that goes to and fro.
    Scanner,
    /// Rings that spread from random places.
    Ripple,
    /// A warm flicker.
    Fire,
}

/// Which way an effect runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// From the first LED to the last.
    #[default]
    Right,
    /// From the last LED to the first.
    Left,
    /// From the middle to both ends.
    Out,
    /// From both ends to the middle.
    In,
}

/// An effect with its settings.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Effect {
    /// What the light does.
    pub kind: EffectKind,
    /// Its colours, up to [`MAX_COLORS`].
    pub colors: Vec<Rgb>,
    /// 0 (slow) to 100 (fast); every step is the same factor.
    #[serde(default = "half")]
    pub speed: u8,
    /// 0 to 100: what [`EffectKind::size_name`] says.
    #[serde(default = "half")]
    pub size: u8,
    /// Which way it runs.
    #[serde(default)]
    pub way: Way,
    /// It runs over all devices that show it, one after the other, instead of over each of them.
    #[serde(default)]
    pub across: bool,
}

fn half() -> u8 {
    50
}

const fn rgb(v: u32) -> Rgb {
    Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Colours that go well together, by name.
pub const PALETTES: [(&str, &[Rgb]); 10] = [
    (
        "Rainbow",
        &[
            rgb(0xFF0000),
            rgb(0xFFC800),
            rgb(0x00FF00),
            rgb(0x00DCFF),
            rgb(0x0000FF),
            rgb(0xFF00C8),
        ],
    ),
    (
        "Sunset",
        &[rgb(0x4B0FA0), rgb(0xD01A78), rgb(0xFF4D2E), rgb(0xFFA21F)],
    ),
    (
        "Synthwave",
        &[rgb(0xFF006E), rgb(0x8338EC), rgb(0x3A86FF), rgb(0x00F5D4)],
    ),
    (
        "Aurora",
        &[rgb(0x00C853), rgb(0x00F5A0), rgb(0x1E9BFF), rgb(0x7B2CFF)],
    ),
    (
        "Ocean",
        &[rgb(0x0010A0), rgb(0x1040FF), rgb(0x0096FF), rgb(0x19DCB4)],
    ),
    ("Ice", &[rgb(0x1428C8), rgb(0x3C8CFF), rgb(0xA0E6FF)]),
    (
        "Forest",
        &[rgb(0x006428), rgb(0x28B428), rgb(0xA0DC28), rgb(0xDCA01E)],
    ),
    (
        "Embers",
        &[rgb(0xA00000), rgb(0xFF2800), rgb(0xFF7800), rgb(0xFFB428)],
    ),
    (
        "Candy",
        &[rgb(0xFF2D78), rgb(0xFF82C8), rgb(0x78C8FF), rgb(0xB478FF)],
    ),
    ("Warm white", &[rgb(0xFF7A18), rgb(0xFF9B3D), rgb(0xFFC074)]),
];

fn palette(name: &str) -> Vec<Rgb> {
    let found = PALETTES.iter().find(|(n, _)| *n == name);
    found.map(|(_, colors)| colors.to_vec()).unwrap_or_default()
}

impl EffectKind {
    /// All of them, in the order they are offered.
    pub const ALL: [Self; 12] = [
        Self::Breathing,
        Self::Heartbeat,
        Self::Cycle,
        Self::Wave,
        Self::Drift,
        Self::Aurora,
        Self::Ocean,
        Self::Twinkle,
        Self::Comet,
        Self::Scanner,
        Self::Ripple,
        Self::Fire,
    ];

    /// Its name on screen.
    pub fn name(self) -> &'static str {
        match self {
            Self::Breathing => "Breathing",
            Self::Heartbeat => "Heartbeat",
            Self::Cycle => "Colour cycle",
            Self::Wave => "Wave",
            Self::Drift => "Colour drift",
            Self::Aurora => "Aurora",
            Self::Ocean => "Ocean",
            Self::Twinkle => "Twinkle",
            Self::Comet => "Comet",
            Self::Scanner => "Scanner",
            Self::Ripple => "Ripple",
            Self::Fire => "Fire",
        }
    }

    /// What [`Effect::size`] is for this effect, if it has it.
    pub fn size_name(self) -> Option<&'static str> {
        match self {
            Self::Breathing | Self::Heartbeat => Some("Depth"),
            Self::Cycle => None,
            Self::Wave | Self::Drift | Self::Aurora | Self::Ocean | Self::Scanner | Self::Ripple => {
                Some("Width")
            }
            Self::Twinkle => Some("Density"),
            Self::Comet => Some("Tail"),
            Self::Fire => Some("Flicker"),
        }
    }

    /// Whether it runs along the LEDs, so that [`Effect::way`] means something.
    pub fn has_way(self) -> bool {
        matches!(self, Self::Wave | Self::Drift | Self::Comet | Self::Scanner)
    }

    /// Whether the place of an LED counts, so that [`Effect::across`] means something.
    pub fn has_place(self) -> bool {
        !matches!(
            self,
            Self::Breathing | Self::Heartbeat | Self::Cycle | Self::Twinkle
        )
    }

    /// The effect as it starts: in the colours `shown` where it lives from the user's colours, else in its own.
    pub fn start(self, shown: &[Rgb]) -> Effect {
        let own = match self {
            Self::Cycle | Self::Wave => palette("Rainbow"),
            Self::Drift => palette("Synthwave"),
            Self::Aurora => palette("Aurora"),
            Self::Ocean => palette("Ocean"),
            Self::Fire => palette("Embers"),
            _ => {
                let mut colors: Vec<Rgb> = Vec::new();
                for c in shown.iter().filter(|c| **c != Rgb::BLACK) {
                    if !colors.contains(c) && colors.len() < MAX_COLORS {
                        colors.push(*c);
                    }
                }
                if colors.is_empty() {
                    vec![Rgb::WHITE]
                } else {
                    colors
                }
            }
        };
        let (speed, size) = match self {
            Self::Breathing => (50, 95),
            Self::Heartbeat => (70, 95),
            Self::Twinkle => (50, 60),
            _ => (50, 50),
        };
        Effect {
            kind: self,
            colors: own,
            speed,
            size,
            way: Way::Right,
            across: true,
        }
    }
}

impl Effect {
    /// The name of its colours, if they are one of [`PALETTES`].
    pub fn palette(&self) -> Option<&'static str> {
        let found = PALETTES.iter().find(|(_, colors)| *colors == self.colors);
        found.map(|(name, _)| *name)
    }

    /// How much faster than usual it runs: a third at 0, three times at 100.
    fn rate(&self) -> f64 {
        9_f64.powf(f64::from(self.speed.min(100)) / 100.0) / 3.0
    }
}

/// One LED on the way of an effect.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spot {
    /// Its place, 0 to 1. `None` if its light is off.
    at: Option<f64>,
    /// Tells it from every other LED.
    seed: u32,
}

/// An effect on one device.
#[derive(Debug, Clone, PartialEq)]
pub struct Play {
    effect: Effect,
    spots: Vec<Spot>,
    /// How far two of its LEDs are apart: nothing that moves is narrower, else it would vanish between them.
    gap: f64,
    /// Its colours as a closed circle, in linear light.
    circle: Vec<[f64; 3]>,
    /// How far the effect was at `since`, in seconds at its usual speed.
    done: f64,
    since: Instant,
}

const STEPS: usize = 256;

impl Play {
    /// `effect` from its beginning at `now`, on a device whose LEDs fill the part `(start, length)` of its way. The LEDs
    /// for which `dark` is true stay off and do not count.
    pub fn new(
        effect: Effect,
        desc: &DeviceDescription,
        dark: impl Fn(usize) -> bool,
        (start, length): (f64, f64),
        now: Instant,
    ) -> Self {
        let mut spots = Vec::with_capacity(desc.led_count());
        let mut places = 0_usize;
        let mut at = vec![None; desc.led_count()];
        for zone in &desc.zones {
            let lit = |i: &usize| *i < desc.led_count() && !dark(*i);
            if let ZoneKind::Matrix { width, map, .. } = &zone.kind {
                // a grid of keys by its columns
                let width = (*width as usize).max(1);
                let mut any = false;
                for (cell, led) in map.iter().enumerate() {
                    let Some(i) = led.map(|led| zone.start + led as usize).filter(lit) else {
                        continue;
                    };
                    at[i] = Some(places + cell % width);
                    any = true;
                }
                places += if any { width } else { 0 };
            } else {
                for i in zone.range().filter(lit) {
                    at[i] = Some(places);
                    places += 1;
                }
            }
        }
        let gap = length / places.max(1) as f64;
        let name = desc.info.id.as_str().bytes();
        let device = name.fold(0_u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
        spots.extend(at.into_iter().enumerate().map(|(i, place)| Spot {
            at: place.map(|p| start + (p as f64 + 0.5) * gap),
            seed: device.wrapping_add(i as u32),
        }));
        Self {
            circle: circle(&effect.colors),
            effect,
            spots,
            gap,
            done: 0.0,
            since: now,
        }
    }

    /// The effect it shows.
    pub fn effect(&self) -> &Effect {
        &self.effect
    }

    /// Goes on where `other` is at `now`, so that a new setting does not make the light jump.
    pub fn follow(&mut self, other: &Self, now: Instant) {
        if self.effect == other.effect {
            (self.done, self.since) = (other.done, other.since);
        } else if self.effect.kind == other.effect.kind {
            (self.done, self.since) = (other.time(now), now);
        }
    }

    fn time(&self, now: Instant) -> f64 {
        self.done + now.saturating_duration_since(self.since).as_secs_f64() * self.effect.rate()
    }

    /// The colour of every LED at `now`, at `level` (0 to 1) of its brightness.
    pub fn colors(&self, now: Instant, level: f64) -> Vec<Rgb> {
        let time = self.time(now);
        let show = |spot: &Spot| {
            let Some(at) = spot.at else {
                return Rgb::BLACK;
            };
            let (color, light) = self.light(time, at, spot.seed);
            lit(color, light * level)
        };
        self.spots.iter().map(show).collect()
    }

    /// Its colours side by side at `level`, without movement: what a device shows when nothing moves the light any more.
    pub fn still(&self, level: f64) -> Vec<Rgb> {
        let show = |spot: &Spot| match spot.at {
            Some(at) if self.effect.kind.has_place() => lit(self.ramp(at), level),
            Some(_) => lit(self.circle[0], level),
            None => Rgb::BLACK,
        };
        self.spots.iter().map(show).collect()
    }

    /// The colour at `at` of the closed circle, where 1 is 0 again.
    fn round(&self, at: f64) -> [f64; 3] {
        self.circle[(at.rem_euclid(1.0) * STEPS as f64) as usize % STEPS]
    }

    /// The colour at `at` from the first colour (0) to the last one (1).
    fn ramp(&self, at: f64) -> [f64; 3] {
        let n = self.effect.colors.len().max(1) as f64;
        self.round(at.clamp(0.0, 1.0) * (n - 1.0) / n)
    }

    /// Colour number `i`, counted round and round.
    fn nth(&self, i: f64) -> [f64; 3] {
        let n = self.effect.colors.len().max(1) as f64;
        self.round((i.rem_euclid(n).floor() + 0.001) / n)
    }

    /// The colour and the light (0 to 1) at the time `t` of an LED at `at`.
    fn light(&self, t: f64, at: f64, seed: u32) -> ([f64; 3], f64) {
        let size = f64::from(self.effect.size.min(100)) / 100.0;
        // how much of the light goes away
        let floor = |light: f64| 1.0 - size * (1.0 - light);
        // four times its colours at size 0, a quarter of them at 100
        let turns = 4_f64.powf(1.0 - 2.0 * size);
        let x = at * turns;
        let way = |p: f64| match self.effect.way {
            Way::Right => p,
            Way::Left => 1.0 - p,
            Way::Out => (2.0 * p - 1.0).abs(),
            Way::In => 1.0 - (2.0 * p - 1.0).abs(),
        };
        let run = way(at);
        let wide = run * turns;
        match self.effect.kind {
            EffectKind::Breathing => {
                // stays low for a moment and peaks shortly, which looks even to the eye; starts at its peak
                let breath = t / 5.0;
                let e = std::f64::consts::E;
                let light = (wave(breath).exp() - 1.0 / e) / (e - 1.0 / e);
                (self.nth(breath + 0.5), floor(light))
            }
            EffectKind::Heartbeat => {
                let beat = t / 2.0;
                let u = beat.rem_euclid(1.0);
                let pulse = |middle: f64| (-((u - middle) / 0.055).powi(2)).exp();
                (self.nth(beat), floor((pulse(0.15) + 0.7 * pulse(0.38)).min(1.0)))
            }
            EffectKind::Cycle => (self.round(t / 24.0), 1.0),
            EffectKind::Wave => (self.round(wide - t / 8.0), 1.0),
            EffectKind::Drift => {
                let place = wide - t / 14.0 + 0.18 * wave(wide * 0.7 + t / 23.0 + 0.25);
                let light = wave(wide * 1.3 - t / 9.0 + 0.3 * wave(t / 31.0));
                (self.round(place), 0.6 + 0.4 * light)
            }
            EffectKind::Aurora => {
                let color = noise(x * 2.5, t / 9.0, 11);
                let light = noise(x * 4.0 + t / 20.0, t / 5.0, 23);
                (self.ramp(color), 0.04 + 0.96 * smooth((light - 0.2) / 0.6))
            }
            EffectKind::Ocean => {
                let swell = wave(x + t / 11.0) + wave(1.7 * x - t / 14.0) + wave(0.6 * x + t / 19.0 + 0.3);
                let height = swell / 6.0 + 0.5;
                let foam = 0.55 * smooth((height - 0.78) / 0.2);
                let color = self.ramp(height).map(|c| c + (1.0 - c) * foam);
                (color, 0.25 + 0.75 * height)
            }
            EffectKind::Twinkle => {
                let own = f64::from(hash(seed, 1));
                let u = t / (3.0 + 3.0 * own) + 7.0 * f64::from(hash(seed, 2));
                let (turn, u) = (u.floor(), u.fract());
                let turn = turn as i64 as u32;
                let on = f64::from(hash(seed, turn.wrapping_mul(2) + 3)) < 0.1 + 0.9 * size;
                let light = if u < 0.25 {
                    smooth(u / 0.25)
                } else {
                    ((1.0 - u) / 0.75).powi(2)
                };
                let color = self.nth(64.0 * f64::from(hash(seed, turn.wrapping_mul(2) + 4)));
                (color, if on { 0.03 + 0.97 * light } else { 0.03 })
            }
            EffectKind::Comet => {
                let tail = (0.1 + 0.9 * size).max(1.5 * self.gap);
                let lap = t / 4.0 - run;
                let behind = lap.rem_euclid(1.0);
                // the head comes up softly, not in one picture
                let head = (0.75 * self.gap).clamp(0.02, 0.2);
                let front = smooth((behind - 1.0 + head) / head);
                let light = (1.0 - behind / tail).max(0.0).powi(2);
                let lap = if front > light { lap + head } else { lap };
                (self.nth(lap), light.max(front))
            }
            EffectKind::Scanner => {
                let turn = t / 5.0;
                let width = (0.08 + 0.5 * size).max(0.9 * self.gap);
                let from = (run - (0.5 - 0.5 * wave(turn))).abs();
                (self.nth(2.0 * turn), smooth(1.0 - from / width))
            }
            EffectKind::Ripple => {
                let drops = t / 2.2;
                let width = (0.05 + 0.25 * size).max(0.8 * self.gap);
                let (mut color, mut light) = (self.circle[0], 0.0);
                for k in 0..3 {
                    let drop = drops.floor() - f64::from(k);
                    let age = drops - drop;
                    let from = f64::from(hash(drop as i64 as u32, 5));
                    let ring = 1.0 - ((at - from).abs() - 0.35 * age).abs() / width;
                    let born = smooth(age / 0.15);
                    let one = smooth(ring) * (1.0 - age / 3.0) * born;
                    if one > light {
                        (color, light) = (self.nth(drop), one);
                    }
                }
                (color, 0.02 + 0.98 * light)
            }
            EffectKind::Fire => {
                let slow = noise(at * 7.0, t / 0.9, 31);
                let fast = noise(at * 17.0, t / 0.4, 37);
                let heat = floor(smooth(0.65 * slow + 0.35 * fast));
                (self.ramp(heat), 0.12 + 0.88 * heat)
            }
        }
    }
}

/// `colors` as a closed circle in linear light, so that nothing gets muddy between them.
fn circle(colors: &[Rgb]) -> Vec<[f64; 3]> {
    let colors = if colors.is_empty() { &[Rgb::WHITE] } else { colors };
    let linear: Vec<_> = colors
        .iter()
        .map(|c| [c.r, c.g, c.b].map(srgb_to_linear))
        .collect();
    let at = |step: usize| {
        let place = step as f64 / STEPS as f64 * linear.len() as f64;
        let (i, k) = (place as usize, place.fract());
        let (a, b) = (linear[i % linear.len()], linear[(i + 1) % linear.len()]);
        [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * k)
    };
    (0..STEPS).map(at).collect()
}

/// `color` as an LED value at `light`. The value is what is dimmed, as the brightness does it.
fn lit(color: [f64; 3], light: f64) -> Rgb {
    let light = light.clamp(0.0, 1.0);
    let [r, g, b] = color.map(|c| (f64::from(linear_to_srgb(c)) * light).round() as u8);
    Rgb::new(r, g, b)
}

/// A swing of one turn: 1 at 0, -1 at a half.
fn wave(turns: f64) -> f64 {
    (turns * TAU).cos()
}

/// 0 below 0, 1 above 1, and a soft step in between.
fn smooth(v: f64) -> f64 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

/// A number from 0 to 1 (not 1 itself) that looks random and is always the same for the same input.
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Soft random hills over the place `x` and the time `y`, 0 to 1.
fn noise(x: f64, y: f64, seed: u32) -> f64 {
    let corner = |dx: f64, dy: f64| {
        let (x, y) = ((x.floor() + dx) as i64 as u32, (y.floor() + dy) as i64 as u32);
        f64::from(hash(x.wrapping_mul(7919).wrapping_add(seed), y))
    };
    let (kx, ky) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let mix = |a: f64, b: f64, k: f64| a + (b - a) * k;
    mix(
        mix(corner(0.0, 0.0), corner(1.0, 0.0), kx),
        mix(corner(0.0, 1.0), corner(1.0, 1.0), kx),
        ky,
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::device::sample_description;

    const RED: Rgb = Rgb::new(255, 0, 0);
    const BLUE: Rgb = Rgb::new(0, 0, 255);

    fn play(effect: Effect) -> Play {
        Play::new(
            effect,
            &sample_description(),
            |_| false,
            (0.0, 1.0),
            Instant::now(),
        )
    }

    /// The brightest channel of LED `led` every 20 ms for `secs` seconds.
    fn curve(play: &Play, led: usize, secs: u64) -> Vec<u8> {
        let at = |i| play.since + Duration::from_millis(20 * i);
        (0..secs * 50)
            .map(|i| play.colors(at(i), 1.0)[led].intensity())
            .collect()
    }

    #[test]
    fn every_effect_moves_and_never_jumps() {
        for kind in EffectKind::ALL {
            for speed in [50, 100] {
                let mut effect = kind.start(&[RED, BLUE]);
                effect.speed = speed;
                let play = play(effect);
                let at = |ms| play.colors(play.since + Duration::from_millis(ms), 1.0);
                let pictures: Vec<_> = (0..1500).map(|i| at(20 * i)).collect();
                assert!(pictures.windows(2).any(|p| p[0] != p[1]), "{kind:?} stands still");
                let step = |a: &Rgb, b: &Rgb| a.intensity().abs_diff(b.intensity());
                let steps = pictures.windows(2).flat_map(|p| p[0].iter().zip(&p[1]));
                let most = steps.map(|(a, b)| step(a, b)).max().unwrap_or(0);
                assert!(
                    most < 120,
                    "{kind:?} jumps by {most} within 20 ms at speed {speed}"
                );
            }
        }
    }

    #[test]
    fn nothing_flashes_more_than_three_times_a_second() {
        for kind in EffectKind::ALL {
            let mut effect = kind.start(&[RED]);
            (effect.speed, effect.size) = (100, 100);
            let play = play(effect);
            for led in 0..7 {
                let light = curve(&play, led, 30);
                // from dark to bright and back is a flash
                let (mut up, mut flashes) = (false, 0);
                for v in light {
                    if !up && v > 153 {
                        (up, flashes) = (true, flashes + 1);
                    } else if v < 102 {
                        up = false;
                    }
                }
                assert!(flashes <= 90, "{kind:?}: {flashes} flashes in 30 s");
            }
        }
    }

    #[test]
    fn breathing_goes_down_and_up_within_five_seconds() {
        let mut effect = EffectKind::Breathing.start(&[RED]);
        let light = curve(&play(effect.clone()), 0, 5);
        assert_eq!(light[0], 255, "it starts bright");
        let low = light.iter().copied().min().expect("a curve");
        assert!((10..=16).contains(&low), "a glow stays: {low}");
        assert!(light[light.len() - 1] > 250);
        effect.size = 100;
        assert_eq!(curve(&play(effect.clone()), 0, 5).into_iter().min(), Some(0));
        // the next breath has the next colour
        effect.colors = vec![RED, BLUE];
        let play = play(effect);
        let peak = |n: u64| play.colors(play.since + Duration::from_secs(5 * n), 1.0)[0];
        assert_eq!([peak(0), peak(1), peak(2)], [RED, BLUE, RED]);
    }

    #[test]
    fn breathing_can_be_seen_at_five_percent() {
        let color = Rgb::new(0x27, 0x5C, 0xFF);
        let play = play(EffectKind::Breathing.start(&[color]));
        let at = |ms| play.colors(play.since + Duration::from_millis(ms), 0.05)[0].b;
        assert_eq!(at(0), 13);
        assert!(at(2500) <= 1);
    }

    #[test]
    fn a_wave_runs_the_way_it_is_told() {
        // a seventh of its way later every LED has the colour of the one before it
        let close = |a: Rgb, b: Rgb| {
            let far = |a: u8, b: u8| a.abs_diff(b) < 12;
            far(a.r, b.r) && far(a.g, b.g) && far(a.b, b.b)
        };
        // the sample has a grid whose keys share columns: its LEDs are not all at places of their own
        let single = |effect: Effect| {
            let mut desc = sample_description();
            for zone in &mut desc.zones {
                zone.kind = ZoneKind::Linear;
            }
            Play::new(effect, &desc, |_| false, (0.0, 1.0), Instant::now())
        };
        for (way, right) in [(Way::Right, true), (Way::Left, false)] {
            let mut effect = EffectKind::Wave.start(&[]);
            effect.way = way;
            let play = single(effect);
            let now = play.colors(play.since, 1.0);
            let then = play.colors(play.since + Duration::from_secs_f64(8.0 / 7.0), 1.0);
            for i in 1..7 {
                let (from, to) = if right { (i - 1, i) } else { (i, i - 1) };
                assert!(
                    close(now[from], then[to]),
                    "{way:?} {i}: {} {}",
                    now[from],
                    then[to]
                );
            }
        }
        let mut effect = EffectKind::Wave.start(&[]);
        effect.way = Way::Out;
        let play = single(effect);
        let out = play.colors(play.since, 1.0);
        assert!(close(out[0], out[6]), "both ends show the same");
    }

    #[test]
    fn a_new_speed_goes_on_from_where_the_light_is() {
        let old = play(EffectKind::Wave.start(&[]));
        let now = old.since + Duration::from_secs(100);
        let mut fast = EffectKind::Wave.start(&[]);
        fast.speed = 100;
        let mut new = Play::new(fast, &sample_description(), |_| false, (0.0, 1.0), now);
        new.follow(&old, now);
        assert_eq!(new.colors(now, 1.0), old.colors(now, 1.0));
        let later = now + Duration::from_secs(1);
        assert_ne!(new.colors(later, 1.0), old.colors(later, 1.0));
        // the same effect on another device is in step with it
        let mut twin = play(EffectKind::Wave.start(&[]));
        twin.follow(&old, now);
        assert_eq!(twin.colors(later, 1.0), old.colors(later, 1.0));
    }

    #[test]
    fn leds_whose_light_is_off_stay_dark_and_take_no_room() {
        let desc = sample_description();
        for kind in EffectKind::ALL {
            let effect = kind.start(&[RED]);
            let play = Play::new(effect, &desc, |i| i < 3, (0.0, 1.0), Instant::now());
            for secs in 0..20 {
                let shown = play.colors(play.since + Duration::from_secs(secs), 1.0);
                assert_eq!(&shown[..3], [Rgb::BLACK; 3], "{kind:?}");
            }
            assert_eq!(&play.still(1.0)[..3], [Rgb::BLACK; 3]);
            assert!(play.still(1.0)[3..].iter().all(|c| *c != Rgb::BLACK), "{kind:?}");
        }
    }

    #[test]
    fn odd_settings_do_no_harm() {
        for kind in EffectKind::ALL {
            let mut effect = kind.start(&[]);
            (effect.colors, effect.speed, effect.size) = (Vec::new(), 255, 255);
            let shown = play(effect).colors(Instant::now() + Duration::from_secs(1_000_000), 7.0);
            assert_eq!(shown.len(), 7);
        }
    }

    #[test]
    fn palettes_are_recognised_and_short_enough() {
        for (name, colors) in PALETTES {
            assert!((2..=MAX_COLORS).contains(&colors.len()), "{name}");
            let mut effect = EffectKind::Wave.start(&[]);
            effect.colors = colors.to_vec();
            assert_eq!(effect.palette(), Some(name));
            effect.colors[0] = Rgb::BLACK;
            assert_eq!(effect.palette(), None);
        }
    }

    #[test]
    fn settings_that_are_missing_get_a_value() {
        let effect: Effect =
            serde_json::from_str(r##"{"kind":"comet","colors":["#FF0000"]}"##).expect("an effect");
        assert_eq!(
            (effect.speed, effect.size, effect.way, effect.across),
            (50, 50, Way::Right, false)
        );
    }
}
