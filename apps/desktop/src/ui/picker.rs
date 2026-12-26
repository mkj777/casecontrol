//! Picking a colour: the quick colours, and a free picker that folds out below them (ADR 0001 #20, #37).

use std::hash::Hash;

use cc_core::Rgb;
use cc_ui::field::FieldLook;
use cc_ui::geom::{Color, Rect};
use cc_ui::icons;
use cc_ui::style::{Align, Cursor, Style};
use cc_ui::theme::{self, ICON, MD, RADIUS, ROUND, SM};
use cc_ui::ui::{Access, Draw, Id, Key, Phase, Role, Ui};
use cc_ui::widgets::popover;

use super::color::{Hsv, SWATCHES, paint, parse_hex};

/// A colour from the picker. Changes come live; the last one of a gesture is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picked {
    pub color: Rgb,
    pub done: bool,
}

/// Height of the free picker's area.
const AREA: f32 = 200.0;
/// Its widest width.
const WIDEST: f32 = 420.0;
/// Side of the thumbs.
const THUMB: f32 = 16.0;
/// The largest hue; 360 would be 0 again.
const HUE_MAX: f32 = 359.9;

/// The state of a picker that is not the colour itself.
#[derive(Debug, Default)]
pub struct Picker {
    /// The free picker is folded out.
    open: bool,
    /// Where its thumbs stand. The hue survives greys and black.
    at: Option<Hsv>,
}

impl Picker {
    /// Adds a picker that stands on `color`, `w` wide.
    pub fn show(&mut self, ui: &mut Ui, w: f32, color: Rgb, disabled: bool) -> Option<Picked> {
        let mut out = None;
        let fade = if disabled { 0.5 } else { 1.0 };
        ui.boxed(Style::col().gap(20.0).fade(fade), |ui| {
            let access = Access::new(Role::Group, "Colours");
            ui.told(Id::NONE, Style::row().wrap().gaps(12.0, 12.0), access, |ui| {
                for (name, c) in SWATCHES {
                    if swatch(ui, name, name, c, ROUND, c == color, disabled) {
                        out = Some(Picked { color: c, done: true });
                    }
                }
                self.toggle(ui, disabled);
            });
            if self.open {
                let style = Style::col().gap(16.0).max_w(WIDEST);
                ui.boxed(style, |ui| {
                    let free = self.free(ui, w.min(WIDEST), color, disabled);
                    out = out.or(free);
                });
            }
        });
        out
    }

    /// The last circle: folds the free picker out and in. It takes no colour from the screen.
    fn toggle(&mut self, ui: &mut Ui, disabled: bool) {
        const NAME: &str = "Custom colour";
        let id = ui.id(NAME);
        if !disabled && ui.clicked(id) {
            self.open = !self.open;
        }
        let hover = ui.hovered(id) && !disabled;
        let (icon, fill) = match (self.open, hover) {
            (true, _) => (theme::TEXT, theme::PRESSED),
            (false, true) => (theme::TEXT, theme::HOVER),
            (false, false) => (theme::TEXT_MUTED, theme::RAISED),
        };
        let line = if self.open || hover {
            theme::TEXT_MUTED
        } else {
            theme::BORDER_STRONG
        };
        let mut style = Style::row()
            .center()
            .size(theme::CONTROL, theme::CONTROL)
            .rigid()
            .radius(ROUND)
            .bg(fill)
            .border(line)
            .hit();
        if !disabled {
            style = style.click().focus();
        }
        let access = Access::new(Role::Button, NAME)
            .checked(self.open)
            .disabled(disabled);
        ui.told(id, style, access, |ui| ui.icon(&icons::PIPETTE, ICON, icon));
        ui.name_tip(id, NAME);
    }

    fn free(&mut self, ui: &mut Ui, w: f32, color: Rgb, disabled: bool) -> Option<Picked> {
        let mut at = match self.at {
            Some(at) if Rgb::from(at) == color => at,
            before => {
                let now = Hsv::from(color);
                let grey = now.s == 0.0 || now.v == 0.0;
                let h = before.filter(|_| grey).map_or(now.h, |b| b.h);
                Hsv { h, ..now }
            }
        };
        let mut done = None;
        let unit = |v: f32, of: f32| (v / of.max(1.0)).clamp(0.0, 1.0);

        // saturation to the right, value to the top
        let id = ui.id("Saturation and brightness");
        if let Some(d) = ui.drag(id).filter(|_| !disabled) {
            (at.s, at.v) = (unit(d.x, w), 1.0 - unit(d.y, AREA));
            done = Some(d.phase == Phase::End);
        }
        let step = |shift: bool| if shift { 0.1 } else { 0.02 };
        ui.key(id, |k, m| {
            let by = step(m.shift);
            match k {
                _ if disabled => return false,
                Key::Left => at.s = (at.s - by).max(0.0),
                Key::Right => at.s = (at.s + by).min(1.0),
                Key::Up => at.v = (at.v + by).min(1.0),
                Key::Down => at.v = (at.v - by).max(0.0),
                _ => return false,
            }
            done = Some(true);
            true
        });
        let hue = ui.id("Hue");
        if let Some(d) = ui.drag(hue).filter(|_| !disabled) {
            at.h = (unit(d.x, w) * 360.0).min(HUE_MAX);
            done = Some(d.phase == Phase::End);
        }
        ui.key(hue, |k, m| {
            let by = step(m.shift) * 360.0;
            match k {
                _ if disabled => return false,
                Key::Left => at.h = (at.h - by).max(0.0),
                Key::Right => at.h = (at.h + by).min(HUE_MAX),
                _ => return false,
            }
            done = Some(true);
            true
        });
        self.at = Some(at);
        let mut out = done.map(|done| Picked {
            color: at.into(),
            done,
        });

        let percent = |v: f32| (v * 100.0).round();
        let value = format!("saturation {}%, brightness {}%", percent(at.s), percent(at.v));
        let grip = |ui: &mut Ui, id, h: f32, radius: f32, cursor, access, shapes| {
            let mut style = Style::row().size(w, h).radius(radius).cursor(cursor).hit();
            if !disabled {
                style = style.drag().focus();
            }
            ui.draw(id, style, Some(access), shapes);
        };
        let area = Rect::new(0.0, 0.0, w, AREA);
        let mut shapes = vec![Draw::Shades(area, RADIUS[1], at.h)];
        shapes.extend(thumb(at.s * w, (1.0 - at.v) * AREA));
        let access = Access::new(Role::Slider, "Saturation and brightness")
            .value(value)
            .disabled(disabled);
        grip(ui, id, AREA, RADIUS[1], Cursor::Cross, access, shapes);
        let mut shapes = vec![Draw::Hues(Rect::new(0.0, 0.0, w, THUMB), ROUND)];
        shapes.extend(thumb(at.h / 360.0 * w, THUMB / 2.0));
        let access = Access::new(Role::Slider, "Hue")
            .range(at.h.round().into(), 0.0, 360.0, 1.0)
            .disabled(disabled);
        grip(ui, hue, THUMB, ROUND, Cursor::Hand, access, shapes);

        ui.boxed(Style::row().gap(12.0), |ui| {
            if let Some(c) = hex(ui, color, disabled) {
                out = Some(Picked { color: c, done: true });
            }
        });
        out
    }
}

/// The colour as text. Taken with Enter or by leaving the field; what is no colour is forgotten.
fn hex(ui: &mut Ui, color: Rgb, disabled: bool) -> Option<Rgb> {
    let id = ui.id("Hex");
    let mut out = None;
    if ui.key(id, |k, _| k == Key::Enter && !disabled).is_some() {
        out = ui.typing(id).and_then(|t| parse_hex(&t));
        ui.reset_field(id);
    } else if let Some(text) = ui.left_text(id).filter(|_| !disabled) {
        out = parse_hex(&text).filter(|c| *c != color);
    }
    let color = out.unwrap_or(color);
    ui.text("Hex", SM, theme::TEXT_MUTED);
    let shown = Style::row()
        .size(24.0, 24.0)
        .rigid()
        .radius(RADIUS[0])
        .bg(paint(color))
        .border(theme::BORDER_STRONG);
    ui.boxed(shown, |_| {});
    let look = FieldLook {
        name: "Hex",
        placeholder: "",
        w: 110.0,
        font: MD.mono(),
        max: 7,
        invalid: false,
        disabled,
    };
    ui.text_field(id, &mut color.to_string(), look);
    out
}

/// A white ring with a dark edge around the point `x`, `y`: visible on every colour.
fn thumb(x: f32, y: f32) -> [Draw; 2] {
    let ring = |side: f32, line: f32, color: Color| {
        let r = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
        Draw::Shape(r, ROUND, Color::CLEAR, line, color, false)
    };
    [
        ring(THUMB + 2.0, 1.0, Color(0x9900_0000)),
        ring(THUMB, 2.0, Color::rgb(0xFF_FFFF)),
    ]
}

/// A button in a colour, 36 pixels large. The `current` one has a ring around it and gets the focus of a panel.
pub fn swatch(
    ui: &mut Ui,
    key: impl Hash,
    name: &str,
    color: Rgb,
    radius: f32,
    current: bool,
    disabled: bool,
) -> bool {
    let id = ui.id(key);
    let clicked = !disabled && ui.clicked(id);
    let line = if ui.hovered(id) && !disabled {
        theme::TEXT_MUTED
    } else {
        theme::BORDER_STRONG
    };
    let side = theme::CONTROL;
    let mut style = Style::row()
        .size(side, side)
        .rigid()
        .radius(radius)
        .bg(paint(color))
        .border(line)
        .hit();
    if !disabled {
        style = style.click().focus();
    }
    if current {
        style = style.first();
    }
    let access = Access::new(Role::Button, name)
        .checked(current)
        .disabled(disabled);
    ui.told(id, style, access, |ui| {
        if current {
            let out = 2.0 * ui.hair(2.0);
            let around = Rect::new(-out, -out, side + 2.0 * out, side + 2.0 * out);
            let ring = Draw::Shape(around, radius + out, Color::CLEAR, 2.0, theme::TEXT, false);
            ui.draw(Id::NONE, Style::row().cover(), None, vec![ring]);
        }
    });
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
    if swatch(ui, name, name, color, ROUND, open, disabled) {
        ui.open(id, None, false);
    }
    let mut out = None;
    popover(ui, id, name, Align::End, |ui| {
        let w = theme::POPOVER - 2.0 * 16.0 - 2.0 * ui.hair(1.0);
        out = ui.boxed(Style::col().w(w), |ui| picker.show(ui, w, color, disabled));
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
        color: Rgb,
        seen: Vec<Picked>,
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            if let Some(p) = self.picker.show(ui, 286.0, self.color, false) {
                self.color = p.color;
                self.seen.push(p);
            }
        }
    }

    fn stage() -> Stage<App> {
        let app = App {
            color: Rgb::new(0xFF, 0x60, 0x00),
            ..App::default()
        };
        Stage::new(app, 286.0, 500.0, 1.0)
    }

    #[test]
    fn a_quick_colour_is_final_at_once() {
        let mut s = stage();
        s.click("Blue");
        let blue = Rgb::new(0, 0, 0xFF);
        assert_eq!(
            s.app.seen,
            [Picked {
                color: blue,
                done: true
            }]
        );
    }

    #[test]
    fn a_drag_over_the_area_is_live_and_ends_with_one_final_colour() {
        let mut s = stage();
        assert!(!s.has("Hue"));
        s.click("Custom colour");
        let r = s.place("Saturation and brightness").expect("the area");
        s.drag(
            (r.x + 2.0, r.y + 2.0),
            (r.x + r.w + 40.0, r.y - 10.0),
            Mods::default(),
        );
        let done: Vec<_> = s.app.seen.iter().map(|p| p.done).collect();
        assert_eq!(done, [false, false, true]);
        assert_eq!(
            s.app.color,
            Rgb::new(0xFF, 0x60, 0x00),
            "the corner is the pure hue"
        );
        assert!(s.has("#FF6000"));
    }

    #[test]
    fn the_hue_survives_black() {
        let mut s = stage();
        s.click("Custom colour").click("Off");
        assert_eq!(s.app.color, Rgb::BLACK);
        s.click("Saturation and brightness");
        let c = Hsv::from(s.app.color);
        assert!((c.h - 22.6).abs() < 2.0, "{c:?}");
    }

    #[test]
    fn a_typed_colour_is_taken_with_enter_and_by_leaving() {
        let mut s = stage();
        s.click("Custom colour").click("Hex");
        s.key_with(Key::Letter('a'), false, true).type_text("0f8");
        assert_eq!(s.app.seen, [], "not while typing");
        s.key(Key::Enter);
        assert_eq!(s.app.color, Rgb::new(0, 0xFF, 0x88));
        assert!(s.has("#00FF88"));
        s.key_with(Key::Letter('a'), false, true)
            .type_text("#112233")
            .key(Key::Tab);
        assert_eq!(s.app.color, Rgb::new(0x11, 0x22, 0x33));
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
}
