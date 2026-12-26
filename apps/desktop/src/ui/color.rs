//! Colours for the picker: hue, saturation and value, hex text, and the quick colours (ADR 0001 #20).

use cc_core::Rgb;
use cc_ui::geom::Color;

/// The quick colours, each next to its place on the colour disc: the first five stand left of it, the others right.
/// "Off" is black, which turns the LEDs off.
pub const SWATCHES: [(&str, Rgb); 10] = [
    ("White", Rgb::WHITE),
    ("Green", Rgb::new(0x00, 0xFF, 0x00)),
    ("Cyan", Rgb::new(0x00, 0xFF, 0xFF)),
    ("Blue", Rgb::new(0x00, 0x00, 0xFF)),
    ("Purple", Rgb::new(0x80, 0x00, 0xFF)),
    ("Off", Rgb::BLACK),
    ("Yellow", Rgb::new(0xFF, 0xD0, 0x00)),
    ("Orange", Rgb::new(0xFF, 0x60, 0x00)),
    ("Red", Rgb::new(0xFF, 0x00, 0x00)),
    ("Magenta", Rgb::new(0xFF, 0x00, 0xFF)),
];

/// Hue in degrees from 0 up to 360, saturation and value from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f32,
    pub s: f32,
    pub v: f32,
}

impl From<Rgb> for Hsv {
    fn from(c: Rgb) -> Self {
        let [r, g, b] = [c.r, c.g, c.b].map(|v| f32::from(v) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == r {
            (g - b) / d
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        Self {
            h: (h * 60.0).rem_euclid(360.0),
            s: if max == 0.0 { 0.0 } else { d / max },
            v: max,
        }
    }
}

impl From<Hsv> for Rgb {
    fn from(Hsv { h, s, v }: Hsv) -> Self {
        let h = h.rem_euclid(360.0) / 60.0;
        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let (r, g, b) = match h as u8 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let [r, g, b] = [r, g, b].map(|p| ((p + v - c) * 255.0).round() as u8);
        Self::new(r, g, b)
    }
}

/// Reads `#RRGGBB`, `#RGB`, `RRGGBB` or `RGB`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    format!("#{}", text.trim().trim_start_matches('#')).parse().ok()
}

/// The different colours in `all`, in their order.
pub fn distinct(all: impl IntoIterator<Item = Rgb>) -> Vec<Rgb> {
    let mut out: Vec<Rgb> = Vec::new();
    for c in all {
        if out.last() != Some(&c) && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// The average of `all`, for the eye (light adds up linearly, not as numbers).
pub fn average(all: &[Rgb]) -> Rgb {
    cc_core::average_linear(all).unwrap_or(Rgb::BLACK)
}

/// How a lamp of the colour `c` looks at `level` (0 to 1). Dimmed lamps still show their colour on screen, as they do
/// to the eye, and it makes no difference whether the colour is dark or the level is low.
pub fn lamp(c: Rgb, level: f32) -> Color {
    let top = f32::from(c.intensity());
    let light = level.clamp(0.0, 1.0) * top / 255.0;
    if light <= 0.0 {
        return cc_ui::theme::LED_OFF;
    }
    let k = 0.35 + 0.65 * light.powf(1.0 / 2.2);
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (f32::from(v) / top * 255.0 * k).round() as u8);
    Color::from_rgb(r, g, b)
}

/// The colour on screen.
pub fn paint(c: Rgb) -> Color {
    Color::from_rgb(c.r, c.g, c.b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_quick_colour_survives_the_way_through_hsv() {
        for (name, c) in SWATCHES {
            assert_eq!(Rgb::from(Hsv::from(c)), c, "{name}");
        }
        for v in (0..=0xFF_FFFF_u32).step_by(4099) {
            let c = Rgb::from(v);
            assert_eq!(Rgb::from(Hsv::from(c)), c);
        }
    }

    #[test]
    fn a_lamp_looks_like_its_light() {
        assert_eq!(lamp(Rgb::BLACK, 1.0), cc_ui::theme::LED_OFF);
        assert_eq!(lamp(Rgb::WHITE, 0.0), cc_ui::theme::LED_OFF);
        assert_eq!(lamp(Rgb::new(0xFF, 0x60, 0), 1.0), Color::rgb(0xFF_6000));
        let half = lamp(Rgb::WHITE, 0.2);
        assert_eq!(
            lamp(Rgb::white_level(20), 1.0),
            half,
            "a dark colour or a low level"
        );
    }

    #[test]
    fn hue_is_an_angle() {
        assert_eq!(Hsv::from(Rgb::new(0xFF, 0, 0)).h, 0.0);
        assert_eq!(Hsv::from(Rgb::new(0, 0xFF, 0)).h, 120.0);
        assert_eq!(Hsv::from(Rgb::new(0xFF, 0, 0xFF)).h, 300.0);
        assert_eq!(Hsv::from(Rgb::new(0x80, 0x80, 0x80)).s, 0.0);
        let all_round = Hsv {
            h: 360.0,
            s: 1.0,
            v: 1.0,
        };
        assert_eq!(Rgb::from(all_round), Rgb::new(0xFF, 0, 0));
    }

    #[test]
    fn hex_is_read_with_and_without_its_sign() {
        let orange = Some(Rgb::new(0xFF, 0x60, 0x00));
        for text in ["#FF6000", "ff6000", " #ff6000 "] {
            assert_eq!(parse_hex(text), orange, "{text:?}");
        }
        assert_eq!(parse_hex("#0f8"), Some(Rgb::new(0x00, 0xFF, 0x88)));
        assert_eq!(parse_hex("0F8"), Some(Rgb::new(0x00, 0xFF, 0x88)));
        for text in ["", "#", "#12345", "#GG0000", "red"] {
            assert_eq!(parse_hex(text), None, "{text:?}");
        }
    }
}
