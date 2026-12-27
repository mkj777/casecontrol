//! The controls of the design system (docs/design-system.md, "Components").
//!
//! A control is described and asked in one go: `if Button::new("Rescan").show(ui) { … }`. Its name is also its id
//! inside the box it stands in; two controls with the same name in one box need [`Button::key`] or a named box.

use std::hash::Hash;

use crate::geom::Color;
use crate::icon::Icon;
use crate::icons;
use crate::style::{Align, Cursor, Justify, Style};
use crate::text::{Font, Wrap};
use crate::theme::{self, ICON, ICON_SM, LG, MD, RADIUS, ROUND, SM};
use crate::ui::{Access, Draw, Id, Key, Phase, Place, Role, Ui};

// ---- buttons --------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Secondary,
    Primary,
    Ghost,
    Danger,
}

/// A button with a label.
#[derive(Debug, Clone, Copy)]
pub struct Button<'a> {
    label: &'a str,
    key: Option<Id>,
    kind: Kind,
    small: bool,
    icon: Option<&'static Icon>,
    /// Shows only the icon.
    square: bool,
    disabled: bool,
    w: Option<f32>,
    first: bool,
    /// Whether what it opens is open, and its name.
    opens: Option<(bool, &'a str)>,
}

impl<'a> Button<'a> {
    /// A plain button.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            key: None,
            kind: Kind::Secondary,
            small: false,
            icon: None,
            square: false,
            disabled: false,
            w: None,
            first: false,
            opens: None,
        }
    }

    /// The one important action.
    pub fn primary(mut self) -> Self {
        self.kind = Kind::Primary;
        self
    }

    /// Only text.
    pub fn ghost(mut self) -> Self {
        self.kind = Kind::Ghost;
        self
    }

    /// Deletes or ends something.
    pub fn danger(mut self) -> Self {
        self.kind = Kind::Danger;
        self
    }

    /// 26 instead of 32 pixels high.
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Shows only the icon, in a square; the label is its name.
    pub fn square(mut self, icon: &'static Icon) -> Self {
        (self.icon, self.square) = (Some(icon), true);
        self
    }

    /// Cannot be used now.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// Fixed width.
    pub fn width(mut self, w: f32) -> Self {
        self.w = Some(w);
        self
    }

    /// Another id than the label.
    pub fn key(mut self, id: Id) -> Self {
        self.key = Some(id);
        self
    }

    /// Has the focus when its dialog opens.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }

    /// Opens a menu: a chevron follows the label, which is cut where the button gets too wide. `name` says what the
    /// label is.
    pub fn opens(mut self, open: bool, name: &'a str) -> Self {
        self.opens = Some((open, name));
        self
    }

    /// Adds the button and returns whether it was clicked.
    pub fn show(self, ui: &mut Ui) -> bool {
        let id = self.key.unwrap_or_else(|| ui.id(self.label));
        let clicked = !self.disabled && ui.clicked(id);
        let (hover, down) = (ui.hovered(id), ui.pressed(id));
        let plain = if down {
            theme::PRESSED
        } else if hover {
            theme::HOVER
        } else {
            theme::RAISED
        };
        let (text, fill) = match self.kind {
            Kind::Ghost if self.disabled => (theme::TEXT_DISABLED, Color::CLEAR),
            _ if self.disabled => (theme::TEXT_DISABLED, theme::RAISED),
            Kind::Primary if hover && !down => (theme::ACCENT_TEXT, theme::ACCENT_HOVER),
            Kind::Primary => (theme::ACCENT_TEXT, theme::ACCENT),
            Kind::Ghost if hover => (theme::TEXT, Color::CLEAR),
            Kind::Ghost => (theme::TEXT_MUTED, Color::CLEAR),
            Kind::Danger => (theme::DANGER, plain),
            Kind::Secondary => (theme::TEXT, plain),
        };
        let (h, pad) = if self.small {
            (theme::CONTROL_SM, 10.0)
        } else {
            (theme::CONTROL, 14.0)
        };
        let (pad, w) = if self.square {
            (0.0, Some(h))
        } else {
            (pad, self.w)
        };
        let mut style = Style::row()
            .center()
            .gap(8.0)
            .h(h)
            .pad2(pad, 0.0)
            .rigid()
            .radius(RADIUS[0])
            .bg(fill)
            .hit();
        if let Some(w) = w {
            style = style.w(w);
        }
        if !self.disabled {
            style = style.click().focus();
        }
        if self.first {
            style = style.first();
        }
        let mut access = Access::new(Role::Button, self.label).disabled(self.disabled);
        if let Some((open, name)) = self.opens {
            access = Access {
                name: name.to_owned(),
                ..access
            }
            .expanded(open);
            style = style.max_w(200.0);
        }
        ui.told(id, style, access, |ui| {
            if let Some(icon) = self.icon {
                ui.icon(icon, ICON, text);
            }
            if self.square {
                return;
            }
            if self.opens.is_none() {
                ui.text(self.label, MD, text);
                return;
            }
            ui.text_cut(self.label, MD, text);
            let chevron = if self.disabled { text } else { theme::TEXT_MUTED };
            ui.icon(&icons::CHEVRON_DOWN, ICON_SM, chevron);
        });
        if self.square {
            ui.name_tip(id, self.label);
        }
        clicked
    }
}

/// How an icon button shows its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tip {
    /// When the pointer rests on it.
    Name,
    /// At once, in a box at its left or right edge.
    Box(Align),
}

/// A button that is only an icon.
#[derive(Debug, Clone, Copy)]
pub struct IconButton<'a> {
    name: &'a str,
    icon: &'static Icon,
    key: Option<Id>,
    pressed: Option<bool>,
    disabled: bool,
    tip: Tip,
    help: Option<&'a str>,
    danger: bool,
    expanded: Option<bool>,
    size: (f32, f32),
    filled: bool,
}

impl<'a> IconButton<'a> {
    /// An icon button; `name` is read by screen readers and shown when the pointer rests on it.
    pub fn new(name: &'a str, icon: &'static Icon) -> Self {
        Self {
            name,
            icon,
            key: None,
            pressed: None,
            disabled: false,
            tip: Tip::Name,
            help: None,
            danger: false,
            expanded: None,
            size: (theme::ICON_BUTTON, theme::ICON_BUTTON),
            filled: false,
        }
    }

    /// Is seen as an area also without the pointer over it.
    pub fn filled(mut self) -> Self {
        self.filled = true;
        self
    }

    /// Another size than the usual square.
    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.size = (w, h);
        self
    }

    /// A toggle that is on or off.
    pub fn pressed(mut self, on: bool) -> Self {
        self.pressed = Some(on);
        self
    }

    /// Cannot be used now.
    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// Shows its name at once in a tooltip.
    pub fn tooltip(mut self, align: Align) -> Self {
        self.tip = Tip::Box(align);
        self
    }

    /// Shows this text in the tooltip instead of its name.
    pub fn help(mut self, text: &'a str, align: Align) -> Self {
        self.help = Some(text);
        self.tip = Tip::Box(align);
        self
    }

    /// Red, for ending something.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Opens and closes something.
    pub fn expanded(mut self, open: bool) -> Self {
        self.expanded = Some(open);
        self
    }

    /// Another id than the name.
    pub fn key(mut self, id: Id) -> Self {
        self.key = Some(id);
        self
    }

    /// Adds the button and returns whether it was clicked.
    pub fn show(self, ui: &mut Ui) -> bool {
        let id = self.key.unwrap_or_else(|| ui.id(self.name));
        let clicked = !self.disabled && ui.clicked(id);
        let on = self.pressed == Some(true);
        let (hover, down) = (ui.hovered(id) && !self.disabled, ui.pressed(id) && !self.disabled);
        let color = if self.disabled {
            theme::TEXT_DISABLED
        } else if self.danger {
            theme::DANGER
        } else if hover || on {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        let fill = if down || on {
            theme::PRESSED
        } else if hover {
            theme::HOVER
        } else if self.filled {
            theme::RAISED
        } else {
            Color::CLEAR
        };
        let mut style = Style::row()
            .center()
            .size(self.size.0, self.size.1)
            .rigid()
            .radius(RADIUS[0])
            .bg(fill)
            .hit();
        if !self.disabled {
            style = style.click().focus();
        }
        let mut access = Access::new(Role::Button, self.name).disabled(self.disabled);
        access.checked = self.pressed;
        access.expanded = self.expanded;
        if let Some(help) = self.help {
            access = access.value(help);
        }
        ui.told(id, style, access, |ui| ui.icon(self.icon, ICON, color));
        match self.tip {
            Tip::Name => ui.name_tip(id, self.name),
            Tip::Box(_) if ui.is_open(id) => {}
            Tip::Box(align) => ui.tooltip(id, self.help.unwrap_or(self.name), align),
        }
        clicked
    }
}

// ---- values ---------------------------------------------------------------------------------------------------------

/// A slider. Changes come live; the last one of a gesture is marked.
#[derive(Debug, Clone, Copy)]
pub struct Slider<'a> {
    /// Its name for screen readers.
    pub name: &'a str,
    /// The value shown.
    pub value: f32,
    /// Smallest value.
    pub min: f32,
    /// Largest value.
    pub max: f32,
    /// Distance between two values.
    pub step: f32,
    /// Cannot be used now.
    pub disabled: bool,
}

/// A value from a [`Slider`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slide {
    /// The new value.
    pub value: f32,
    /// The gesture is over: this value stays.
    pub done: bool,
}

/// Diameter of a slider's thumb.
const THUMB: f32 = 16.0;

/// Moves the value `now` of the box `id` with the pointer, the keyboard or a screen reader. The range is its smallest
/// and largest value and the step between two; it lies `length` long from `start` on in the box.
fn steer(
    ui: &mut Ui,
    id: Id,
    now: f32,
    [min, max, step]: [f32; 3],
    (start, length): (f32, f32),
) -> Option<Slide> {
    let snap = |v: f32| (min + ((v - min) / step).round() * step).clamp(min, max);
    if let Some(d) = ui.drag(id) {
        let t = ((d.x - start) / length.max(1.0)).clamp(0.0, 1.0);
        let value = snap(min + t * (max - min));
        let done = d.phase == Phase::End;
        return (done || value != now).then_some(Slide { value, done });
    }
    if let Some(v) = ui.asked_value(id) {
        let value = snap(v as f32);
        return Some(Slide { value, done: true });
    }
    let mut by = 0.0;
    ui.key(id, |k, m| {
        let far = if m.shift { 10.0 } else { 1.0 };
        by = match k {
            Key::Right | Key::Up => far,
            Key::Left | Key::Down => -far,
            Key::PageUp => 10.0,
            Key::PageDown => -10.0,
            Key::Home => f32::MIN,
            Key::End => f32::MAX,
            _ => return false,
        };
        true
    });
    (by != 0.0).then(|| Slide {
        value: snap((now + by * step).clamp(min, max)),
        done: true,
    })
}

impl Slider<'_> {
    /// Adds the slider in a box of the style `style` (its width).
    pub fn show(self, ui: &mut Ui, style: Style) -> Option<Slide> {
        let id = ui.id(self.name);
        let range = [self.min, self.max, self.step];
        let mut out = None;
        if !self.disabled {
            let w = ui.rect(id).map_or(THUMB + 1.0, |r| r.w);
            out = steer(ui, id, self.value, range, (THUMB / 2.0, w - THUMB));
        }
        let value = out.map_or(self.value, |s| s.value).clamp(self.min, self.max);
        let hot = ui.hovered(id) || ui.dragging(id);
        let mut style = style.h(THUMB).hit().radius(ROUND);
        if !self.disabled {
            style = style.drag().focus().cursor(Cursor::Hand);
        }
        let (track, range) = if self.disabled {
            (theme::BORDER_STRONG, theme::TEXT_DISABLED)
        } else {
            (theme::TEXT_DISABLED, theme::ACCENT)
        };
        let thumb = if hot && !self.disabled {
            theme::ACCENT_HOVER
        } else {
            range
        };
        let at = (value - self.min) / (self.max - self.min).max(f32::EPSILON);
        let access = Access::new(Role::Slider, self.name)
            .range(value.into(), self.min.into(), self.max.into(), self.step.into())
            .disabled(self.disabled);
        ui.draw(
            id,
            style,
            Some(access),
            vec![Draw::Slider {
                at,
                track,
                range,
                thumb,
            }],
        );
        out
    }
}

/// A brightness in percent: a bar as full as its value. All of it is the handle, and the wheel works over it.
#[derive(Debug, Clone, Copy)]
pub struct Dimmer<'a> {
    /// Its name for screen readers.
    pub name: &'a str,
    /// The value shown.
    pub percent: u8,
    /// Width in logical pixels.
    pub w: f32,
    /// Cannot be used now.
    pub disabled: bool,
}

/// Height of a brightness bar.
const DIMMER: f32 = 40.0;
/// What a notch of the wheel changes in percent.
const DIMMER_NOTCH: f32 = 5.0;

impl Dimmer<'_> {
    /// Adds the bar.
    pub fn show(self, ui: &mut Ui) -> Option<Slide> {
        let id = ui.id(self.name);
        let now = f32::from(self.percent.min(100));
        let mut out = None;
        if !self.disabled {
            let notches = ui.wheel(id);
            out = if notches == 0.0 {
                steer(ui, id, now, [0.0, 100.0, 1.0], (0.0, self.w))
            } else {
                let value = (now + notches * DIMMER_NOTCH).round().clamp(0.0, 100.0);
                Some(Slide { value, done: true })
            };
        }
        let value = out.map_or(now, |s| s.value);
        let hot = (ui.hovered(id) || ui.dragging(id)) && !self.disabled;
        let whole = Style::row().size(self.w, DIMMER).radius(RADIUS[1]);
        let mut style = whole.rigid().bg(theme::TROUGH).hit();
        if self.disabled {
            style = style.fade(0.5);
        } else {
            style = style.drag().focus().wheel().cursor(Cursor::Hand);
        }
        let access = Access::new(Role::Slider, self.name)
            .range(value.into(), 0.0, 100.0, 1.0)
            .disabled(self.disabled);
        let content = |ui: &mut Ui, color: Color| {
            let row = whole.at(0.0, 0.0).pad2(12.0, 0.0).justify(Justify::Between);
            ui.boxed(row, |ui| {
                ui.icon(&icons::SUN, 18.0, color);
                ui.text(&value.to_string(), MD.tabular(), color);
            });
        };
        let full = if hot { theme::ACCENT_HOVER } else { theme::ACCENT };
        ui.told(id, style, access, |ui| {
            content(ui, theme::TEXT_MUTED);
            // the full part lies over it and shows the same in dark
            let part = Style::row().size(self.w * value / 100.0, DIMMER);
            ui.boxed(part.at(0.0, 0.0).clip(), |ui| {
                ui.boxed(whole.at(0.0, 0.0).bg(full), |_| {});
                content(ui, theme::ACCENT_TEXT);
            });
        });
        out
    }
}

/// A field for a whole number, with its range next to it.
#[derive(Debug, Clone, Copy)]
pub struct NumberField<'a> {
    /// Its name for screen readers.
    pub name: &'a str,
    /// The value.
    pub value: i64,
    /// Smallest value.
    pub min: i64,
    /// Largest value.
    pub max: i64,
    /// Cannot be used now.
    pub disabled: bool,
}

impl NumberField<'_> {
    /// Adds the field and returns a new value once it is entered: with Enter, by leaving the field, or step by step.
    pub fn show(self, ui: &mut Ui) -> Option<i64> {
        let id = ui.id(self.name);
        let digits = |v: i64| v.to_string().len();
        let zero = ui.measure("0", MD);
        let w = (digits(self.min).max(digits(self.max)) as f32 + 1.0) * zero + 16.0;
        let parse = |t: &str| t.trim().parse::<i64>().ok().map(|v| v.clamp(self.min, self.max));
        let mut step = 0;
        let mut entered = None;
        ui.key(id, |k, _| {
            match k {
                _ if self.disabled => return false,
                Key::Up => step = 1,
                Key::Down => step = -1,
                Key::PageUp => step = 10,
                Key::PageDown => step = -10,
                Key::Home => entered = Some(self.min),
                Key::End => entered = Some(self.max),
                Key::Enter => {}
                _ => return false,
            }
            entered = entered.or(Some(i64::MIN));
            true
        });
        let wheel = if self.disabled { 0.0 } else { ui.wheel(id) };
        if wheel != 0.0 {
            step = if wheel > 0.0 { 1 } else { -1 };
            entered = Some(i64::MIN);
        }
        let mut out = None;
        if let Some(to) = entered {
            // from what is typed, not from what was there before
            let typed = ui.typing(id).and_then(|t| parse(&t)).unwrap_or(self.value);
            let v = if to == i64::MIN { typed + step } else { to };
            out = Some(v.clamp(self.min, self.max));
            ui.reset_field(id);
        } else if let Some(text) = ui.left_text(id).filter(|_| !self.disabled) {
            out = parse(&text);
        }
        let value = out.unwrap_or(self.value);
        let mut text = value.to_string();
        ui.boxed(Style::row().gap(8.0).rigid(), |ui| {
            ui.text_field(
                id,
                &mut text,
                crate::field::FieldLook {
                    name: self.name,
                    placeholder: "",
                    w,
                    font: MD.tabular(),
                    small: true,
                    max: 9,
                    invalid: false,
                    secret: false,
                    disabled: self.disabled,
                },
            );
            ui.text(&format!("{} to {}", self.min, self.max), SM, theme::TEXT_MUTED);
        });
        out.filter(|v| *v != self.value)
    }
}

/// The picture of a switch.
fn track(ui: &mut Ui, on: bool, disabled: bool) {
    let (line, fill) = if on {
        (theme::ACCENT, theme::ACCENT)
    } else {
        (theme::TEXT_DISABLED, Color::CLEAR)
    };
    let track = Style::row()
        .size(36.0, 20.0)
        .rigid()
        .radius(ROUND)
        .bg(fill)
        .border(line)
        .fade(if disabled { 0.5 } else { 1.0 });
    ui.boxed(track, |ui| {
        let (x, color) = if on {
            (20.0, theme::ACCENT_TEXT)
        } else {
            (4.0, theme::TEXT_MUTED)
        };
        let knob = Style::row().at(x, 4.0).size(12.0, 12.0).radius(ROUND).bg(color);
        ui.boxed(knob, |_| {});
    });
}

/// A switch without a label; `name` is read by screen readers and shown when the pointer rests on it. Returns the new
/// state.
pub fn toggle(ui: &mut Ui, name: &str, on: bool, disabled: bool) -> Option<bool> {
    let id = ui.id(name);
    let flipped = !disabled && ui.clicked(id);
    let on = on != flipped;
    let mut style = Style::row().rigid().radius(ROUND).hit();
    if !disabled {
        style = style.click().focus();
    }
    let access = Access::new(Role::Switch, name).checked(on).disabled(disabled);
    ui.told(id, style, access, |ui| track(ui, on, disabled));
    ui.name_tip(id, name);
    flipped.then_some(on)
}

/// A switch with its label on the left. The whole row can be clicked. Returns the new state.
pub fn switch(ui: &mut Ui, label: &str, hint: &str, on: bool, disabled: bool) -> Option<bool> {
    let id = ui.id(label);
    let flipped = !disabled && ui.clicked(id);
    let on = on != flipped;
    let mut style = Style::row().gap(16.0).radius(RADIUS[0]).hit();
    if !disabled {
        style = style.click().focus();
    }
    let mut access = Access::new(Role::Switch, label).checked(on).disabled(disabled);
    if !hint.is_empty() {
        access = access.value(hint);
    }
    ui.told(id, style, access, |ui| {
        labels(ui, label, hint, disabled);
        track(ui, on, disabled);
    });
    flipped.then_some(on)
}

/// What a row of settings is about, and smaller below it what there is to know. Takes the room that is left.
pub fn labels(ui: &mut Ui, label: &str, hint: &str, disabled: bool) {
    ui.boxed(Style::col().fill().min_w(0.0), |ui| {
        let color = if disabled {
            theme::TEXT_DISABLED
        } else {
            theme::TEXT
        };
        ui.text_wrap(label, MD, color);
        if !hint.is_empty() {
            ui.text_wrap(hint, SM, theme::TEXT_MUTED);
        }
    });
}

/// A box to tick. Returns the new state.
fn checkbox(ui: &mut Ui, key: impl Hash, name: &str, on: bool, disabled: bool) -> Option<bool> {
    let id = ui.id(key);
    let flipped = !disabled && ui.clicked(id);
    let on = on != flipped;
    let hover = ui.hovered(id) && !disabled;
    let (fill, line) = match (on, disabled) {
        (true, false) => (theme::ACCENT, theme::ACCENT),
        (true, true) => (theme::TEXT_DISABLED, theme::TEXT_DISABLED),
        (false, true) => (theme::SURFACE, theme::BORDER),
        (false, false) => (
            theme::RAISED,
            if hover {
                theme::TEXT_MUTED
            } else {
                theme::TEXT_DISABLED
            },
        ),
    };
    let mut style = Style::row()
        .center()
        .size(18.0, 18.0)
        .rigid()
        .radius(4.0)
        .bg(fill)
        .border(line)
        .hit();
    if !disabled {
        style = style.click().focus();
    }
    let access = Access::new(Role::CheckBox, name).checked(on).disabled(disabled);
    ui.told(id, style, access, |ui| {
        if on {
            ui.icon_thick(&icons::CHECK, ICON_SM, 2.0, theme::ACCENT_TEXT);
        }
    });
    flipped.then_some(on)
}

/// A [`checkbox`] with its label, which can be clicked too.
pub fn option(ui: &mut Ui, key: impl Hash, label: &str, on: bool, disabled: bool) -> Option<bool> {
    let row = ui.id(key);
    let by_label = !disabled && ui.clicked(row);
    let mut style = Style::row().gap(8.0).min_h(24.0).rigid().hit();
    if !disabled {
        style = style.click().cursor(Cursor::Arrow);
    }
    ui.named(row, style, |ui| {
        let by_box = checkbox(ui, "box", label, on != by_label, disabled);
        ui.text(label, MD, theme::TEXT);
        by_box.or(by_label.then_some(!on))
    })
}

/// A choice of a few short options, all visible, that share the width. Returns the index of a newly chosen one.
pub fn segmented(ui: &mut Ui, name: &str, options: &[&str], chosen: usize, disabled: bool) -> Option<usize> {
    let id = ui.id(name);
    let mut out = None;
    let style = Style::row()
        .h(theme::CONTROL_SM)
        .pad(2.0)
        .align(Align::Stretch)
        .radius(RADIUS[0])
        .bg(theme::RAISED);
    ui.told(
        id,
        style,
        Access::new(Role::RadioGroup, name).disabled(disabled),
        |ui| {
            for (i, o) in options.iter().enumerate() {
                let seg = ui.id(i);
                let mut to = (!disabled && ui.clicked(seg)).then_some(i);
                let n = options.len();
                ui.key(seg, |k, _| {
                    to = match k {
                        _ if disabled => return false,
                        Key::Left | Key::Up => Some((i + n - 1) % n),
                        Key::Right | Key::Down => Some((i + 1) % n),
                        _ => return false,
                    };
                    true
                });
                if let Some(to) = to {
                    ui.set_focus(id.with(to));
                    out = Some(to).filter(|t| *t != chosen);
                }
                let on = out.unwrap_or(chosen) == i;
                let color = if disabled {
                    theme::TEXT_DISABLED
                } else if on || ui.hovered(seg) {
                    theme::TEXT
                } else {
                    theme::TEXT_MUTED
                };
                let mut style = Style::row()
                    .center()
                    .fill()
                    .min_w(0.0)
                    .radius(RADIUS[0] - 2.0)
                    .bg(if on { theme::PRESSED } else { Color::CLEAR })
                    .hit();
                if !disabled {
                    style = style.click();
                    // one stop for Tab: the chosen one, or the first
                    if on || (chosen >= n && i == 0) || ui.focused(seg) {
                        style = style.focus();
                    }
                }
                let access = Access::new(Role::RadioButton, *o).checked(on).disabled(disabled);
                ui.told(seg, style, access, |ui| ui.text(o, MD, color));
            }
        },
    );
    out
}

// ---- menus ----------------------------------------------------------------------------------------------------------

/// An entry of a menu.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    label: &'a str,
    checked: Option<bool>,
    disabled: bool,
    line: bool,
    hint: &'a str,
    first: bool,
}

impl<'a> Entry<'a> {
    /// An action.
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            checked: None,
            disabled: false,
            line: false,
            hint: "",
            first: false,
        }
    }

    /// One of several to choose from; the chosen one has a check mark.
    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }

    /// Cannot be used now; `why` is shown when the pointer rests on it.
    pub fn disabled(mut self, on: bool, why: &'a str) -> Self {
        self.disabled = on;
        self.hint = if on { why } else { "" };
        self
    }

    /// Has a line above it.
    pub fn line(mut self) -> Self {
        self.line = true;
        self
    }
}

/// The menu `id`, if it is open: at the point it was opened at, or at `place`. Returns the chosen entry.
pub fn menu(
    ui: &mut Ui,
    id: Id,
    name: &str,
    place: Place,
    min_w: f32,
    entries: &[Entry<'_>],
) -> Option<usize> {
    if !ui.is_open(id) {
        return None;
    }
    let mut out = None;
    let checks = entries.iter().any(|e| e.checked.is_some());
    let style = Style::col()
        .min_w(min_w.max(theme::MENU_MIN))
        .pad(4.0)
        .radius(RADIUS[1])
        .bg(theme::SURFACE)
        .border(theme::BORDER_STRONG)
        .shadow()
        .scroll();
    ui.panel(id, place, style, Access::new(Role::Menu, name), |ui| {
        for (i, e) in entries.iter().enumerate() {
            if e.line {
                ui.boxed(Style::col().pad2(0.0, 4.0), |ui| {
                    ui.boxed(Style::row().h(0.0).line_top(theme::BORDER), |_| {});
                });
            }
            let item = ui.id(i);
            if !e.disabled {
                // the pointer and the arrow keys move the same highlight
                if ui.hovered(item) && !ui.focused(item) && ui.pointer_moved() {
                    ui.set_focus(item);
                }
                if ui.clicked(item) {
                    out = Some(i);
                }
            }
            let hot = ui.focused(item) && !e.disabled;
            let mut style = Style::row()
                .h(28.0)
                .pad2(10.0, 0.0)
                .gap(if checks { 0.0 } else { 8.0 })
                .radius(RADIUS[0])
                .bg(if hot { theme::HOVER } else { Color::CLEAR })
                .hit()
                .no_ring();
            if !e.disabled {
                style = style.click().focus();
            }
            if e.first {
                style = style.first();
            }
            let role = if e.checked.is_some() {
                Role::MenuItemRadio
            } else {
                Role::MenuItem
            };
            let mut access = Access::new(role, e.label).disabled(e.disabled);
            access.checked = e.checked;
            ui.told(item, style, access, |ui| {
                if checks {
                    ui.boxed(Style::row().size(24.0, ICON_SM).rigid(), |ui| {
                        if e.checked == Some(true) {
                            ui.icon(&icons::CHECK, ICON_SM, theme::TEXT);
                        }
                    });
                }
                let color = if e.disabled {
                    theme::TEXT_DISABLED
                } else {
                    theme::TEXT
                };
                ui.text_cut(e.label, MD, color);
            });
            if !e.hint.is_empty() {
                ui.name_tip(item, e.hint);
            }
        }
    });
    if out.is_some() {
        ui.close();
    }
    out
}

/// A list of options behind a small button that says which one is chosen. Returns the index of a newly chosen one.
pub fn select(
    ui: &mut Ui,
    name: &str,
    options: &[(&str, bool)],
    chosen: usize,
    align: Align,
    disabled: bool,
) -> Option<usize> {
    let id = ui.id(name);
    let toggled =
        !disabled && (ui.clicked(id) || ui.key(id, |k, _| matches!(k, Key::Down | Key::Up)).is_some());
    if toggled {
        ui.open(id, None, true);
    }
    let open = ui.is_open(id);
    let hot = !disabled && (open || ui.hovered(id));
    let mut style = Style::row()
        .h(theme::CONTROL_SM)
        .max_w(160.0)
        .gap(6.0)
        .pads(10.0, 0.0, 8.0, 0.0)
        .radius(RADIUS[0])
        .bg(if hot { theme::HOVER } else { theme::RAISED })
        .hit();
    if !disabled {
        style = style.click().focus();
    }
    let label = options.get(chosen).map_or("", |o| o.0);
    let access = Access::new(Role::Select, name)
        .value(label)
        .expanded(open)
        .disabled(disabled);
    let (text, icon) = if disabled {
        (theme::TEXT_DISABLED, theme::TEXT_DISABLED)
    } else {
        (theme::TEXT, theme::TEXT_MUTED)
    };
    ui.told(id, style, access, |ui| {
        ui.text_in(Id::NONE, Style::row().min_w(0.0), label, MD, Wrap::Ellipsis, text);
        ui.icon(&icons::CHEVRON_DOWN, ICON_SM, icon);
    });
    let entries: Vec<Entry<'_>> = options
        .iter()
        .enumerate()
        .map(|(i, (label, off))| Entry {
            first: i == chosen,
            ..Entry::new(label).checked(i == chosen).disabled(*off, "")
        })
        .collect();
    menu(ui, id, name, Place::Below(id, align, 4.0), 0.0, &entries).filter(|i| *i != chosen)
}

/// The panel below the button `id`, if it is open.
pub fn popover(ui: &mut Ui, id: Id, name: &str, align: Align, f: impl FnOnce(&mut Ui)) {
    let style = Style::col()
        .max_w(theme::POPOVER)
        .pad(16.0)
        .radius(RADIUS[1])
        .bg(theme::SURFACE)
        .border(theme::BORDER_STRONG)
        .shadow();
    ui.panel(
        id,
        Place::Below(id, align, 8.0),
        style,
        Access::new(Role::Group, name),
        f,
    );
}

// ---- pages ----------------------------------------------------------------------------------------------------------

/// The title of a page, in the room that is left in its row.
pub fn title(ui: &mut Ui, text: &str) {
    let access = Access::new(Role::Heading, text).level(1);
    ui.told(Id::NONE, Style::row().fill().min_w(0.0), access, |ui| {
        ui.text_cut(text, LG, theme::TEXT);
    });
}

/// The title of a dialog or of a page without anything else.
fn heading(ui: &mut Ui, text: &str) {
    let access = Access::new(Role::Heading, text).level(2);
    ui.told(Id::NONE, Style::col(), access, |ui| {
        ui.text_wrap(text, LG, theme::TEXT);
    });
}

/// The small title of a group.
pub fn caption(ui: &mut Ui, text: &str) {
    let access = Access::new(Role::Heading, text).level(2);
    ui.told(Id::NONE, Style::col(), access, |ui| {
        ui.text_wrap(text, SM, theme::TEXT_MUTED);
    });
}

/// What a notice is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Tone {
    Info,
    Warning,
    Error,
}

/// A message on the page: a first line and smaller lines below it.
pub fn notice(ui: &mut Ui, tone: Tone, text: &str, details: &[&str]) {
    notice_with(ui, tone, text, details, |_| {});
}

/// A message on the page with controls below it.
pub fn notice_with(ui: &mut Ui, tone: Tone, text: &str, details: &[&str], f: impl FnOnce(&mut Ui)) {
    let edge = match tone {
        Tone::Info => None,
        Tone::Warning => Some(theme::WARNING),
        Tone::Error => Some(theme::DANGER),
    };
    let role = if tone == Tone::Error {
        Role::Alert
    } else {
        Role::Status
    };
    let outer = Style::col().radius(RADIUS[1]);
    let outer = match edge {
        Some(c) => outer.bg(c).pads(3.0 - ui.hair(1.0), 0.0, 0.0, 0.0),
        None => outer,
    };
    let inner = Style::col()
        .gap(4.0)
        .pad2(12.0, 10.0)
        .radius(RADIUS[1])
        .bg(theme::SURFACE)
        .border(theme::BORDER_STRONG);
    ui.told(Id::NONE.with(text), outer, Access::new(role, text), |ui| {
        ui.boxed(inner, |ui| {
            if tone == Tone::Error {
                ui.text_select("text", text, MD, theme::TEXT);
            } else {
                ui.text_wrap(text, MD, theme::TEXT);
            }
            for (i, d) in details.iter().enumerate() {
                if tone == Tone::Error {
                    ui.text_select(i, d, SM, theme::TEXT_MUTED);
                } else {
                    ui.text_wrap(d, SM, theme::TEXT_MUTED);
                }
            }
            f(ui);
        });
    });
}

/// Why a page is empty and, in `f`, what to do about it: a sentence or two and at most one button.
pub fn empty_state<R>(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    let style = Style::col().align(Align::Start).gap(12.0).pad2(0.0, 24.0);
    ui.boxed(style, |ui| {
        heading(ui, title);
        f(ui)
    })
}

/// Names below each other, and next to each of them what `value` adds for it.
pub fn pairs(ui: &mut Ui, font: Font, names: &[&str], mut value: impl FnMut(&mut Ui, usize)) {
    let w = names.iter().map(|n| ui.measure(n, font)).fold(0.0, f32::max);
    ui.boxed(Style::col().gap(8.0), |ui| {
        for (i, name) in names.iter().enumerate() {
            ui.boxed(Style::row().align(Align::Start).gap(16.0), |ui| {
                let left = Style::row().w(w).rigid();
                ui.text_in(Id::NONE, left, name, font, Wrap::No, theme::TEXT_MUTED);
                ui.boxed(Style::col().grow().min_w(0.0), |ui| value(ui, i));
            });
        }
    });
}

/// Room inside a dialog, at each side.
const DIALOG_PAD: f32 = 20.0;

/// Width of the content of a dialog.
pub fn dialog_width(ui: &Ui) -> f32 {
    theme::DIALOG.min(ui.size().0 - 32.0) - 2.0 * (DIALOG_PAD + ui.hair(1.0))
}

/// A dialog over the page: a title, what `body` adds, and buttons on the right. Returns what `actions` returns.
/// While `busy` it cannot be dismissed. The second value is whether it was dismissed.
pub fn dialog<R>(
    ui: &mut Ui,
    title: &str,
    role: Role,
    busy: bool,
    body: impl FnOnce(&mut Ui),
    actions: impl FnOnce(&mut Ui) -> R,
) -> (Option<R>, bool) {
    let id = Id::NONE.with(("dialog", title));
    let dismissed = ui.dismissed(id) && !busy;
    let mut out = None;
    let w = theme::DIALOG.min(ui.size().0 - 32.0);
    let style = Style::col()
        .w(w)
        .max_h(ui.most() - 32.0)
        .pad(DIALOG_PAD)
        .radius(RADIUS[2])
        .bg(theme::SURFACE)
        .border(theme::BORDER_STRONG)
        .shadow()
        .scroll();
    ui.dialog(id, style, Access::new(role, title), |ui| {
        heading(ui, title);
        ui.space(0.0, 10.0);
        ui.boxed(Style::col().gap(10.0), body);
        ui.space(0.0, 20.0);
        out = Some(ui.boxed(Style::row().gap(8.0).justify(Justify::End), actions));
    });
    (out, dismissed)
}

/// A question before an action. Returns whether it was confirmed (`Some(true)`) or cancelled.
pub fn confirm(
    ui: &mut Ui,
    title: &str,
    text: &[&str],
    label: &str,
    danger: bool,
    busy: bool,
) -> Option<bool> {
    let body = |ui: &mut Ui| {
        for t in text {
            ui.text_wrap(t, MD, theme::TEXT_MUTED);
        }
    };
    let (answer, dismissed) = dialog(ui, title, Role::AlertDialog, busy, body, |ui| {
        let cancel = Button::new("Cancel").first().disabled(busy).show(ui);
        let yes = Button::new(label).disabled(busy);
        let yes = if danger { yes.danger() } else { yes.primary() };
        (yes.show(ui), cancel)
    });
    match answer {
        Some((true, _)) => Some(true),
        Some((_, true)) => Some(false),
        _ => dismissed.then_some(false),
    }
}
