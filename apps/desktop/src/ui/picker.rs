//! Picking a colour: a disc of all hues with the quick colours beside it, and the colour as text (ADR 0001 #20, #50).

use std::hash::Hash;

use cc_core::Rgb;
use cc_ui::field::FieldLook;
use cc_ui::geom::{Color, Rect};
use cc_ui::scene::DISC_FULL;
use cc_ui::style::{Align, Cursor, Justify, Style};
use cc_ui::theme::{self, ROUND, SM};
use cc_ui::ui::{Access, Draw, Id, Key, Phase, Role, Ui};
use cc_ui::widgets::popover;

use super::color::{Hsv, SWATCHES, paint, parse_hex};

/// A colour from the picker. Changes come live; the last one of a gesture is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked {
    pub color: Rgb,
    /// It comes from the disc, which says nothing about how bright it is.
    pub hue: bool,
    pub done: bool,
}

impl Picked {
    /// A colour that was chosen as it is.
    pub fn exact(color: Rgb) -> Self {
        Self {
            color,
            hue: false,
            done: true,
        }
    }
}

/// Diameter of the disc.
const DISC: f32 = 180.0;
/// How far from the middle a pure colour is.
const REACH: f32 = DISC / 2.0 * DISC_FULL;
/// Diameter of the mark on the disc, and of the marks if there are several colours.
const MARK: f32 = 20.0;
const DOT: f32 = 10.0;
/// Diameter of the quick colours, and how far around them a click still counts.
pub const QUICK: f32 = 18.0;
const AROUND: f32 = 4.0;
/// What the disc is dimmed to where only white is possible.
const ONLY_WHITE: f32 = 0.15;

/// The state of a picker that is not the colour itself.
#[derive(Debug, Default)]
pub struct Picker {
    /// Where the mark stands. The hue survives white.
    at: Option<Hsv>,
}

impl Picker {
    /// Adds a picker `w` wide that stands on `colors`. A picked colour is as bright as possible. `only_white`: the
    /// lamps have no colour.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        w: f32,
        colors: &[Rgb],
        only_white: bool,
        disabled: bool,
    ) -> Option<Picked> {
        let mut out = None;
        let access = Access::new(Role::Group, "Colours");
        let row = Style::row().w(w).align(Align::Stretch).justify(Justify::Between);
        ui.told(Id::NONE, row, access, |ui| {
            let (left, right) = SWATCHES.split_at(SWATCHES.len() / 2);
            let mut column = |ui: &mut Ui, some: &[(&str, Rgb)]| {
                let style = Style::col().rigid().justify(Justify::Between).pad(-AROUND);
                ui.boxed(style, |ui| {
                    for (name, c) in some {
                        let off = disabled || (only_white && !matches!(*c, Rgb::WHITE | Rgb::BLACK));
                        if swatch(ui, name, name, *c, QUICK, colors == [*c], off) {
                            out = Some(Picked::exact(*c));
                        }
                    }
                });
            };
            column(ui, left);
            let picked = self.disc(ui, colors, only_white, disabled);
            column(ui, right);
            out = out.or(picked);
        });
        out
    }

    fn disc(&mut self, ui: &mut Ui, colors: &[Rgb], only_white: bool, disabled: bool) -> Option<Picked> {
        const NAME: &str = "Hue and saturation";
        let off = only_white || disabled;
        let now = colors.first().map(|c| Hsv::from(*c));
        let mut at = match (self.at, now) {
            (Some(at), Some(now)) if now.s == 0.0 => Hsv { h: at.h, ..now },
            (_, now) => now.unwrap_or(Hsv {
                h: 0.0,
                s: 0.0,
                v: 1.0,
            }),
        };
        let id = ui.id(NAME);
        let mut done = None;
        if let Some(d) = ui.drag(id).filter(|_| !off) {
            let (x, y) = (d.x - DISC / 2.0, DISC / 2.0 - d.y);
            let s = x.hypot(y) / REACH;
            at = Hsv {
                h: y.atan2(x).to_degrees().rem_euclid(360.0),
                // the middle is white without a steady hand
                s: if s < 0.05 { 0.0 } else { s.min(1.0) },
                v: 1.0,
            };
            done = Some(d.phase == Phase::End);
        }
        ui.key(id, |k, m| {
            let by = if m.shift { 5.0 } else { 1.0 };
            match k {
                _ if off => return false,
                Key::Left => at.h = (at.h + 2.0 * by).rem_euclid(360.0),
                Key::Right => at.h = (at.h - 2.0 * by).rem_euclid(360.0),
                Key::Up => at.s = step(at.s, 0.02 * by),
                Key::Down => at.s = step(at.s, -0.02 * by),
                _ => return false,
            }
            at.v = 1.0;
            done = Some(true);
            true
        });
        self.at = Some(at);
        let out = done.map(|done| Picked {
            color: at.into(),
            hue: true,
            done,
        });

        let mut shapes = vec![Draw::Disc(Rect::new(0.0, 0.0, DISC, DISC))];
        if !only_white {
            match (out, colors) {
                (Some(_), _) => mark(&mut shapes, at, MARK),
                (None, [one]) if *one != Rgb::BLACK => mark(&mut shapes, at, MARK),
                (None, some) => {
                    let mut there: Vec<(f32, f32)> = Vec::new();
                    for c in some.iter().filter(|c| **c != Rgb::BLACK) {
                        let hsv = Hsv::from(*c);
                        let (x, y) = place(hsv);
                        // marks do not cover each other
                        if there.iter().all(|t| (t.0 - x).hypot(t.1 - y) >= DOT) {
                            there.push((x, y));
                            mark(&mut shapes, hsv, DOT);
                        }
                    }
                }
            }
        }
        let mut style = Style::row().size(DISC, DISC).rigid().radius(ROUND).hit();
        if off {
            style = style.fade(if only_white { ONLY_WHITE } else { 0.5 });
        } else {
            style = style.drag().focus().cursor(Cursor::Cross);
        }
        let value = format!("hue {}°, saturation {}%", at.h.round(), (at.s * 100.0).round());
        let access = Access::new(Role::Slider, NAME).value(value).disabled(off);
        ui.boxed(Style::row().size(DISC, DISC).rigid(), |ui| {
            ui.draw(id, style, Some(access), shapes);
            if only_white {
                let over = Style::row().cover().align(Align::Center).justify(Justify::Center);
                ui.boxed(over, |ui| ui.text("White only", SM, theme::TEXT_MUTED));
            }
        });
        out
    }
}

/// A saturation one step on, without what the steps before lost to rounding.
fn step(s: f32, by: f32) -> f32 {
    (((s + by) * 100.0).round() / 100.0).clamp(0.0, 1.0)
}

/// Where a colour stands on the disc.
fn place(at: Hsv) -> (f32, f32) {
    let (sin, cos) = at.h.to_radians().sin_cos();
    let r = at.s * REACH;
    (DISC / 2.0 + cos * r, DISC / 2.0 - sin * r)
}

/// A filled ring at the place of a colour: visible on every hue.
fn mark(shapes: &mut Vec<Draw>, at: Hsv, side: f32) {
    let (x, y) = place(at);
    let ring = |side: f32, fill: Color, line: f32, color: Color| {
        let r = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
        Draw::Shape(r, ROUND, fill, line, color, false)
    };
    let pure = Rgb::from(Hsv { v: 1.0, ..at });
    shapes.push(ring(side + 2.0, Color::CLEAR, 1.0, Color(0x8C00_0000)));
    let line = if side < MARK { 1.5 } else { 2.5 };
    shapes.push(ring(side, paint(pure), line, Color::rgb(0xFF_FFFF)));
}

/// The colour as text, if it is one. Taken with Enter or by leaving the field; what is no colour is forgotten.
pub fn hex(ui: &mut Ui, colors: &[Rgb], disabled: bool) -> Option<Rgb> {
    let id = ui.id("Hex");
    let one = match colors {
        [one] => Some(*one),
        _ => None,
    };
    let mut out = None;
    if ui.key(id, |k, _| k == Key::Enter && !disabled).is_some() {
        out = ui.typing(id).and_then(|t| parse_hex(&t));
        ui.reset_field(id);
    } else if let Some(text) = ui.left_text(id).filter(|_| !disabled) {
        out = parse_hex(&text).filter(|c| Some(*c) != one);
    }
    let mut text = out.or(one).map(|c| c.to_string()).unwrap_or_default();
    let look = FieldLook {
        name: "Hex",
        placeholder: if colors.len() > 1 { "Mixed" } else { "#RRGGBB" },
        w: 78.0,
        font: SM.mono(),
        small: true,
        max: 7,
        invalid: false,
        secret: false,
        disabled,
    };
    ui.text_field(id, &mut text, look);
    out
}

/// A round button in a colour, `side` wide; it reaches a little further than it looks. The `current` one has a ring.
pub fn swatch(
    ui: &mut Ui,
    key: impl Hash,
    name: &str,
    color: Rgb,
    side: f32,
    current: bool,
    disabled: bool,
) -> bool {
    let id = ui.id(key);
    let clicked = !disabled && ui.clicked(id);
    let line = if ui.hovered(id) && !disabled {
        theme::TEXT
    } else if color == Rgb::BLACK {
        theme::TEXT_DISABLED
    } else {
        Color::CLEAR
    };
    let all = side + 2.0 * AROUND;
    let mut style = Style::row().size(all, all).rigid().radius(ROUND).hit();
    if disabled {
        style = style.fade(ONLY_WHITE);
    } else {
        style = style.click().focus();
    }
    let access = Access::new(Role::Button, name)
        .checked(current)
        .disabled(disabled);
    let circle = Rect::new(AROUND, AROUND, side, side);
    let mut shapes = vec![Draw::Shape(circle, ROUND, paint(color), 1.0, line, false)];
    if current {
        let ring = Rect::new(0.0, 0.0, all, all);
        shapes.push(Draw::Shape(ring, ROUND, Color::CLEAR, 2.0, theme::TEXT, false));
    }
    ui.draw(id, style, Some(access), shapes);
    ui.name_tip(id, name);
    clicked
}

/// A circle in a colour that opens a picker below it.
pub fn color_button(
    ui: &mut Ui,
    picker: &mut Picker,
    name: &str,
    color: Rgb,
    disabled: bool,
) -> Option<Picked> {
    let id = ui.id(name);
    if disabled && ui.is_open(id) {
        ui.close();
    }
    let open = ui.is_open(id);
    ui.boxed(Style::row().rigid().pad(-AROUND), |ui| {
        if swatch(ui, name, name, color, QUICK, open, disabled) {
            ui.open(id, None, false);
        }
    });
    let mut out = None;
    popover(ui, id, name, Align::End, |ui| {
        let w = DISC + 2.0 * (QUICK + 16.0);
        ui.boxed(Style::col().w(w).gap(14.0), |ui| {
            out = picker.show(ui, w, &[color], false, disabled);
            ui.boxed(Style::row().justify(Justify::End), |ui| {
                if let Some(c) = hex(ui, &[color], disabled) {
                    out = Some(Picked::exact(c));
                }
            });
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use cc_ui::stage::Stage;
    use cc_ui::ui::Mods;

    use super::*;

    #[derive(Default)]
    struct App {
        picker: Picker,
        colors: Vec<Rgb>,
        only_white: bool,
        seen: Vec<Picked>,
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            let mut picked = self.picker.show(ui, 340.0, &self.colors, self.only_white, false);
            if let Some(color) = hex(ui, &self.colors, false) {
                picked = Some(Picked::exact(color));
            }
            if let Some(p) = picked {
                self.colors = vec![p.color];
                self.seen.push(p);
            }
        }
    }

    const ORANGE: Rgb = Rgb::new(0xFF, 0x60, 0x00);

    fn stage(colors: &[Rgb]) -> Stage<App> {
        let app = App {
            colors: colors.to_vec(),
            ..App::default()
        };
        Stage::new(app, 340.0, 500.0, 1.0)
    }

    #[test]
    fn a_quick_colour_is_final_at_once() {
        let mut s = stage(&[ORANGE]);
        s.click("Blue");
        assert_eq!(s.app.seen, [Picked::exact(Rgb::new(0, 0, 0xFF))]);
    }

    #[test]
    fn a_drag_over_the_disc_is_live_and_ends_with_one_final_colour() {
        let mut s = stage(&[ORANGE]);
        let r = s.place("Hue and saturation").expect("the disc");
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        // from the middle straight up and out of the disc
        s.drag((x, y), (x, y - 200.0), Mods::default());
        let done: Vec<_> = s.app.seen.iter().map(|p| p.done).collect();
        assert_eq!(done, [false, false, true]);
        assert_eq!(s.app.seen[0].color, Rgb::WHITE, "the middle is white");
        assert_eq!(
            s.app.colors,
            [Rgb::new(0x80, 0xFF, 0x00)],
            "up is between yellow and green"
        );
        s.drag((r.x + r.w - 2.0, y), (r.x + r.w - 2.0, y), Mods::default());
        assert_eq!(s.app.colors, [Rgb::new(0xFF, 0, 0)], "red is at the right");
    }

    #[test]
    fn the_keys_turn_the_hue_and_it_survives_white() {
        let mut s = stage(&[Rgb::new(0, 0, 0xFF)]);
        s.key(Key::Tab);
        for _ in 0..4 {
            s.key(Key::Tab);
        }
        s.key(Key::Tab);
        assert_eq!(s.focus(), Some("Hue and saturation"));
        for _ in 0..10 {
            s.key_with(Key::Down, true, false);
        }
        assert_eq!(s.app.colors, [Rgb::WHITE]);
        for _ in 0..10 {
            s.key_with(Key::Up, true, false);
        }
        assert_eq!(s.app.colors, [Rgb::new(0, 0, 0xFF)]);
        s.key_with(Key::Right, true, false);
        let hue = Hsv::from(s.app.colors[0]).h;
        assert!((229.0..231.0).contains(&hue), "{hue}");
    }

    #[test]
    fn lamps_that_are_only_white_take_no_colour() {
        let mut s = stage(&[Rgb::WHITE]);
        s.app.only_white = true;
        s.refresh().click("Hue and saturation").click("Red");
        assert_eq!(s.app.seen, []);
        s.click("Off");
        assert_eq!(s.app.colors, [Rgb::BLACK]);
    }

    #[test]
    fn a_typed_colour_is_taken_with_enter_and_by_leaving() {
        let mut s = stage(&[ORANGE]);
        assert!(s.has("#FF6000"));
        s.click("Hex");
        s.key_with(Key::Letter('a'), false, true).type_text("0f8");
        assert_eq!(s.app.seen, [], "not while typing");
        s.key(Key::Enter);
        assert_eq!(s.app.colors, [Rgb::new(0, 0xFF, 0x88)]);
        assert!(s.has("#00FF88"));
        s.key_with(Key::Letter('a'), false, true)
            .type_text("#112233")
            .key(Key::Tab);
        assert_eq!(s.app.colors, [Rgb::new(0x11, 0x22, 0x33)]);
        let before = s.app.seen.len();
        s.click("Hex")
            .key_with(Key::Letter('a'), false, true)
            .type_text("red")
            .key(Key::Tab);
        assert!(s.has("#112233"), "{:?}", s.texts());
        s.click("Hex").key(Key::Tab);
        assert_eq!(
            s.app.seen.len(),
            before,
            "neither nonsense nor the same colour is a change"
        );
    }

    #[test]
    fn several_colours_have_no_text_and_nothing_is_taken_from_it() {
        let mut s = stage(&[ORANGE, Rgb::WHITE]);
        assert!(s.has("Mixed"), "{:?}", s.texts());
        s.click("Hex").key(Key::Tab);
        assert_eq!(s.app.seen, []);
        s.click("Hex").type_text("ff6000").key(Key::Enter);
        assert_eq!(s.app.colors, [ORANGE]);
    }
}
