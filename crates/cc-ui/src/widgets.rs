//! The controls of the design system (docs/design-system.md, "Components").
//!
//! A control is described and asked in one go: `if Button::new("Rescan").show(ui) { … }`. Its name is also its id
//! inside the box it stands in; two controls with the same name in one box need [`Button::key`] or a named box.

use std::hash::Hash;

use crate::geom::{Color, Rect};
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

    /// 28 instead of 36 pixels high.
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
        let edge = if hover {
            theme::BORDER_STRONG
        } else {
            theme::BORDER
        };
        let (text, fill, line) = match self.kind {
            Kind::Ghost if self.disabled => (theme::TEXT_DISABLED, Color::CLEAR, Color::CLEAR),
            _ if self.disabled => (theme::TEXT_DISABLED, theme::RAISED, theme::BORDER),
            Kind::Primary if hover && !down => (theme::ACCENT_TEXT, theme::ACCENT_HOVER, theme::ACCENT_HOVER),
            Kind::Primary => (theme::ACCENT_TEXT, theme::ACCENT, theme::ACCENT),
            Kind::Ghost if hover => (theme::TEXT, Color::CLEAR, Color::CLEAR),
            Kind::Ghost => (theme::TEXT_MUTED, Color::CLEAR, Color::CLEAR),
            Kind::Danger => (theme::DANGER, plain, if hover { theme::DANGER } else { edge }),
            Kind::Secondary => (theme::TEXT, plain, edge),
        };
        let (h, pad) = if self.small {
            (theme::CONTROL_SM, 12.0)
        } else {
            (theme::CONTROL, 16.0)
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
            .radius(RADIUS[1])
            .bg(fill)
            .border(line)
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

/// A button of the window's own title bar: as high as the strip, with a thin icon. Returns whether it was clicked.
/// `maximize` marks the one over which Windows offers its layouts.
pub fn window_button(ui: &mut Ui, name: &str, icon: &'static Icon, maximize: bool) -> bool {
    let id = ui.id(("window", icon.0));
    let clicked = ui.clicked(id);
    let (color, fill) = if ui.pressed(id) {
        (theme::TEXT, theme::PRESSED)
    } else if ui.hovered(id) {
        (theme::TEXT, theme::HOVER)
    } else {
        (theme::TEXT_MUTED, Color::CLEAR)
    };
    let mut style = Style::row()
        .center()
        .size(46.0, theme::TITLEBAR)
        .rigid()
        .bg(fill)
        .click()
        .cursor(Cursor::Arrow)
        .focus()
        .ring_inside();
    if maximize {
        style = style.maximize();
    }
    ui.told(id, style, Access::new(Role::Button, name), |ui| {
        ui.icon_thick(icon, ICON_SM, ICON_SM / 24.0, color);
    });
    ui.name_tip(id, name);
    clicked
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
        }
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
        } else {
            Color::CLEAR
        };
        let mut style = Style::row()
            .center()
            .size(theme::ICON_BUTTON, theme::ICON_BUTTON)
            .rigid()
            .radius(RADIUS[1])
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

impl Slider<'_> {
    /// Adds the slider in a box of the style `style` (its width).
    pub fn show(self, ui: &mut Ui, style: Style) -> Option<Slide> {
        let id = ui.id(self.name);
        let mut out = None;
        if !self.disabled {
            let snap = |v: f32| {
                let steps = ((v - self.min) / self.step).round();
                (self.min + steps * self.step).clamp(self.min, self.max)
            };
            if let Some(d) = ui.drag(id) {
                let w = ui.rect(id).map_or(THUMB + 1.0, |r| r.w);
                let t = ((d.x - THUMB / 2.0) / (w - THUMB).max(1.0)).clamp(0.0, 1.0);
                let value = snap(self.min + t * (self.max - self.min));
                let done = d.phase == Phase::End;
                if done || value != self.value {
                    out = Some(Slide { value, done });
                }
            }
            if let Some(v) = ui.asked_value(id) {
                out = Some(Slide {
                    value: snap(v as f32),
                    done: true,
                });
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
            if by != 0.0 {
                let value = snap((self.value + by * self.step).clamp(self.min, self.max));
                out = Some(Slide { value, done: true });
            }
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
        let w = (digits(self.min).max(digits(self.max)) + 4) as f32 * zero;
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
        ui.boxed(Style::row().gap(12.0).rigid(), |ui| {
            ui.text_field(
                id,
                &mut text,
                crate::field::FieldLook {
                    name: self.name,
                    placeholder: "",
                    w,
                    font: MD.tabular(),
                    max: 9,
                    invalid: false,
                    disabled: self.disabled,
                },
            );
            ui.text(&format!("{} to {}", self.min, self.max), SM, theme::TEXT_MUTED);
        });
        out.filter(|v| *v != self.value)
    }
}

/// A switch with its label on the left. The whole row can be clicked. Returns the new state.
pub fn switch(ui: &mut Ui, label: &str, hint: &str, on: bool, disabled: bool) -> Option<bool> {
    let id = ui.id(label);
    let flipped = !disabled && ui.clicked(id);
    let on = on != flipped;
    let mut style = Style::row()
        .align(Align::Start)
        .max_w(640.0)
        .radius(RADIUS[1])
        .hit();
    if !disabled {
        style = style.click().focus();
    }
    let mut access = Access::new(Role::Switch, label).checked(on).disabled(disabled);
    if !hint.is_empty() {
        access = access.value(hint);
    }
    ui.told(id, style, access, |ui| {
        ui.boxed(Style::col().min_w(0.0), |ui| {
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
        ui.boxed(Style::row().fill().min_w(24.0), |_| {});
        let (line, fill) = if on {
            (theme::ACCENT, theme::ACCENT)
        } else {
            (theme::TEXT_DISABLED, theme::RAISED)
        };
        let track = Style::row()
            .size(40.0, 22.0)
            .rigid()
            .radius(ROUND)
            .bg(fill)
            .border(line)
            .fade(if disabled { 0.5 } else { 1.0 });
        ui.boxed(Style::row().pads(0.0, 1.0, 0.0, 0.0).rigid(), |ui| {
            ui.boxed(track, |ui| {
                let (x, color) = if on {
                    (22.0, theme::ACCENT_TEXT)
                } else {
                    (4.0, theme::TEXT_MUTED)
                };
                ui.boxed(
                    Style::row().at(x, 4.0).size(14.0, 14.0).radius(ROUND).bg(color),
                    |_| {},
                );
            });
        });
    });
    flipped.then_some(on)
}

/// A box to tick. Returns the new state.
pub fn checkbox(ui: &mut Ui, key: impl Hash, name: &str, on: bool, disabled: bool) -> Option<bool> {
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
        .h(theme::CONTROL)
        .pad(2.0)
        .align(Align::Stretch)
        .radius(RADIUS[1])
        .bg(theme::RAISED)
        .border(theme::BORDER_STRONG);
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
                    .radius(RADIUS[1] - 3.0)
                    .bg(if on { theme::HOVER } else { Color::CLEAR })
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
                .h(theme::CONTROL_SM)
                .pad2(12.0, 0.0)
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
                    ui.boxed(Style::row().size(32.0, ICON_SM).rigid(), |ui| {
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

/// A list of options behind a field with a chevron. Returns the index of a newly chosen one.
pub fn select(
    ui: &mut Ui,
    name: &str,
    options: &[(&str, bool)],
    chosen: usize,
    w: Option<f32>,
    disabled: bool,
) -> Option<usize> {
    let id = ui.id(name);
    let widest = options.iter().map(|o| ui.measure(o.0, MD)).fold(0.0, f32::max);
    let w = w.unwrap_or((widest + 12.0 + 8.0 + ICON_SM + 8.0 + 2.0).min(320.0));
    let toggled =
        !disabled && (ui.clicked(id) || ui.key(id, |k, _| matches!(k, Key::Down | Key::Up)).is_some());
    if toggled {
        ui.open(id, None, true);
    }
    let open = ui.is_open(id);
    let line = if disabled {
        theme::BORDER
    } else if open || ui.focused(id) {
        theme::ACCENT
    } else if ui.hovered(id) {
        theme::TEXT_DISABLED
    } else {
        theme::BORDER_STRONG
    };
    let mut style = Style::row()
        .size(w, theme::CONTROL)
        .gap(8.0)
        .pads(12.0, 0.0, 8.0, 0.0)
        .radius(RADIUS[1])
        .bg(if disabled { theme::SURFACE } else { theme::RAISED })
        .border(line)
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
        ui.text_in(
            Id::NONE,
            Style::row().fill().min_w(0.0),
            label,
            MD,
            Wrap::Ellipsis,
            text,
        );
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
    menu(ui, id, name, Place::Below(id, Align::Start, 4.0), w, &entries).filter(|i| *i != chosen)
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

/// A page title.
pub fn title(ui: &mut Ui, text: &str) {
    let access = Access::new(Role::Heading, text).level(1);
    ui.told(Id::NONE, Style::row().min_w(0.0), access, |ui| {
        ui.text_cut(text, theme::XL, theme::TEXT);
    });
}

/// A section title.
pub fn heading(ui: &mut Ui, text: &str) {
    let access = Access::new(Role::Heading, text).level(2);
    ui.told(Id::NONE, Style::col(), access, |ui| {
        ui.text_wrap(text, LG.bold(), theme::TEXT);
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
    let measure = ui.measure("0", MD) * 60.0 + 40.0;
    let outer = Style::col().max_w(measure).radius(RADIUS[1]);
    let outer = match edge {
        Some(c) => outer.bg(c).pads(3.0 - ui.hair(1.0), 0.0, 0.0, 0.0),
        None => outer,
    };
    let inner = Style::col()
        .gap(4.0)
        .pad2(20.0, 16.0)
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

/// A small label with a round border.
pub fn badge(ui: &mut Ui, text: &str, color: Color, line: Color) {
    let style = Style::row().pad2(8.0, 2.0).rigid().radius(ROUND).border(line);
    ui.boxed(style, |ui| ui.text(text, SM, color));
}

/// Why a page is empty and, in `f`, what to do about it: a sentence or two and at most one button.
pub fn empty_state<R>(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    let measure = ui.measure("0", MD) * 56.0;
    let style = Style::col()
        .align(Align::Start)
        .gap(16.0)
        .max_w(measure)
        .pad2(0.0, 56.0);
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
            ui.boxed(Style::row().align(Align::Start).gap(24.0), |ui| {
                let left = Style::row().w(w).rigid();
                ui.text_in(Id::NONE, left, name, font, Wrap::No, theme::TEXT_MUTED);
                ui.boxed(Style::col().grow().min_w(0.0), |ui| value(ui, i));
            });
        }
    });
}

/// A row of a list with lines between the rows.
pub fn list_row(ui: &mut Ui, first: bool, name: &str, f: impl FnOnce(&mut Ui)) {
    let mut style = Style::row()
        .gap(16.0)
        .min_h(72.0)
        .pad2(8.0, 16.0)
        .line_bottom(theme::BORDER);
    if first {
        style = style.line_top(theme::BORDER);
    }
    ui.told(Id::NONE, style, Access::new(Role::ListItem, name), |ui| {
        ui.text(name, LG, theme::TEXT);
        f(ui);
    });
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
    let w = theme::DIALOG.min(ui.size().0 - 48.0);
    let style = Style::col()
        .w(w)
        .max_h(ui.size().1 - 48.0)
        .pad(24.0)
        .radius(RADIUS[2])
        .bg(theme::SURFACE)
        .border(theme::BORDER_STRONG)
        .shadow()
        .scroll();
    ui.dialog(id, style, Access::new(role, title), |ui| {
        heading(ui, title);
        ui.space(0.0, 16.0);
        ui.boxed(Style::col().gap(12.0), body);
        ui.space(0.0, 24.0);
        out = Some(ui.boxed(Style::row().gap(12.0).justify(Justify::End), actions));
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

/// A short message in the bottom right corner. Returns whether it was dismissed.
pub fn toast(ui: &mut Ui, text: &str) -> bool {
    let id = Id::NONE.with("toast");
    let style = Style::row()
        .gap(12.0)
        .max_w(theme::DIALOG)
        .pads(16.0, 8.0, 8.0, 8.0)
        .radius(RADIUS[1])
        .bg(theme::RAISED)
        .border(theme::BORDER_STRONG)
        .shadow()
        .hit();
    ui.over(
        id,
        Place::Corner(24.0),
        style,
        Some(Access::new(Role::Status, text)),
        |ui| {
            ui.text_in(
                Id::NONE,
                Style::row().grow().min_w(0.0),
                text,
                MD,
                Wrap::Words,
                theme::TEXT,
            );
            IconButton::new("Dismiss", &icons::X).show(ui)
        },
    )
}

/// Text that wraps, in which one word is a link. Returns whether that was clicked.
pub fn text_with_link(ui: &mut Ui, text: &str, word: &str, font: Font, color: Color) -> bool {
    let gap = ui.measure("o o", font) - ui.measure("oo", font);
    let mut clicked = false;
    ui.told(
        Id::NONE,
        Style::row().wrap().gaps(gap, 0.0),
        Access::new(Role::Group, text),
        |ui| {
            for w in text.split(' ') {
                if w == word {
                    clicked = link(ui, w, font);
                } else {
                    ui.text(w, font, color);
                }
            }
        },
    );
    clicked
}

/// A text with a line under it that can be clicked.
pub fn link(ui: &mut Ui, label: &str, font: Font) -> bool {
    let id = ui.id(label);
    let clicked = ui.clicked(id);
    let style = Style::col().click().focus().rigid().radius(RADIUS[0]);
    ui.told(id, style, Access::new(Role::Link, label), |ui| {
        ui.text(label, font, theme::TEXT);
        let y = font.line() * 0.84;
        let w = ui.measure(label, font);
        let line = Draw::Shape(
            Rect::new(0.0, y, w, 1.0),
            0.0,
            theme::TEXT,
            0.0,
            Color::CLEAR,
            false,
        );
        ui.draw(Id::NONE, Style::row().cover(), None, vec![line]);
    });
    clicked
}
