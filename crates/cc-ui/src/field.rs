//! Typing: the one-line text field, and selecting text that can only be read.
//!
//! Positions are UTF-16 units, as DirectWrite counts them.

use std::time::{Duration, Instant};

use crate::geom::{Color, Rect};
use crate::style::Style;
use crate::text::{Font, Wrap};
use crate::theme;
use crate::ui::{Access, Command, Content, Draw, Edit, Id, Key, Phase, Role, Ui};

/// Half a blink of the caret.
const BLINK: Duration = Duration::from_millis(530);
/// The caret stops blinking this long after the last input, so that an idle window does nothing.
const BLINKS_FOR: Duration = Duration::from_secs(5);

/// A text as UTF-16 units.
fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn text_of(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// What a field shows of its text: for a secret one a dot per unit, so that positions stay the same.
fn visible(text: &str, secret: bool) -> String {
    if secret {
        "•".repeat(text.encode_utf16().count())
    } else {
        text.to_owned()
    }
}

/// What kind of character a unit belongs to: words are runs of the same kind.
fn kind(unit: u16) -> u8 {
    match char::from_u32(u32::from(unit)) {
        Some(c) if c.is_whitespace() => 0,
        Some(c) if c.is_alphanumeric() || c == '_' => 1,
        // half of a pair counts as a letter
        None => 1,
        Some(_) => 2,
    }
}

/// The position one step from `at`, never inside a surrogate pair.
fn step(text: &[u16], at: usize, forward: bool) -> usize {
    let low = |i: usize| text.get(i).is_some_and(|u| (0xDC00..0xE000).contains(u));
    if forward {
        let to = (at + 1).min(text.len());
        if low(to) { to + 1 } else { to }
    } else {
        let to = at.saturating_sub(1);
        if to > 0 && low(to) { to - 1 } else { to }
    }
}

/// The position one word from `at`.
fn step_word(text: &[u16], mut at: usize, forward: bool) -> usize {
    if forward {
        if let Some(&u) = text.get(at) {
            let k = kind(u);
            while at < text.len() && kind(text[at]) == k {
                at += 1;
            }
        }
        while at < text.len() && kind(text[at]) == 0 {
            at += 1;
        }
    } else {
        while at > 0 && kind(text[at - 1]) == 0 {
            at -= 1;
        }
        if at > 0 {
            let k = kind(text[at - 1]);
            while at > 0 && kind(text[at - 1]) == k {
                at -= 1;
            }
        }
    }
    at
}

/// The word around `at`.
fn word_at(text: &[u16], at: usize) -> (usize, usize) {
    let Some(k) = text.get(at).or(text.last()).map(|u| kind(*u)) else {
        return (0, 0);
    };
    let mut from = at.min(text.len() - 1);
    while from > 0 && kind(text[from - 1]) == k {
        from -= 1;
    }
    let mut to = at.min(text.len());
    while to < text.len() && kind(text[to]) == k {
        to += 1;
    }
    (from, to)
}

/// Where words start, counted in characters.
pub(crate) fn word_starts(text: &str) -> Vec<usize> {
    let kinds: Vec<u8> = text
        .chars()
        .map(|c| kind(c.encode_utf16(&mut [0; 2])[0]))
        .collect();
    let starts = |i: &usize| kinds[*i] != 0 && (*i == 0 || kinds[*i - 1] != kinds[*i]);
    (0..kinds.len()).filter(starts).collect()
}

impl Edit {
    pub(crate) fn new(id: Id, text: &str, now: Instant) -> Self {
        Self {
            id,
            text: text.to_owned(),
            from: 0,
            to: units(text).len(),
            shift: 0.0,
            undo: Vec::new(),
            redo: Vec::new(),
            since: now,
            caret: Rect::default(),
        }
    }

    pub(crate) fn select_all(&mut self) {
        (self.from, self.to) = (0, units(&self.text).len());
    }

    fn range(&self) -> (usize, usize) {
        (self.from.min(self.to), self.from.max(self.to))
    }

    /// Replaces the selection.
    fn put(&mut self, with: &str) {
        let (a, b) = self.range();
        let mut u = units(&self.text);
        let with: Vec<u16> = units(with);
        self.undo.push((std::mem::take(&mut self.text), self.to));
        self.redo.clear();
        let to = a + with.len();
        u.splice(a..b, with);
        self.text = text_of(&u);
        (self.from, self.to) = (to, to);
    }

    /// Goes to `to`; the selection grows with Shift.
    fn go(&mut self, to: usize, keep: bool) {
        self.to = to;
        if !keep {
            self.from = to;
        }
    }

    /// Changes the text or the selection. Returns false for keys that mean nothing here, and a text for the clipboard.
    fn key(&mut self, key: Key, shift: bool, ctrl: bool) -> (bool, Option<String>) {
        let u = units(&self.text);
        let (a, b) = self.range();
        match key {
            Key::Left | Key::Right => {
                let forward = key == Key::Right;
                let to = if a != b && !shift && !ctrl {
                    if forward { b } else { a }
                } else if ctrl {
                    step_word(&u, self.to, forward)
                } else {
                    step(&u, self.to, forward)
                };
                self.go(to, shift);
            }
            Key::Home => self.go(0, shift),
            Key::End => self.go(u.len(), shift),
            Key::Backspace | Key::Delete => {
                if a == b {
                    let forward = key == Key::Delete;
                    self.from = if ctrl {
                        step_word(&u, a, forward)
                    } else {
                        step(&u, a, forward)
                    };
                }
                if self.from != self.to {
                    self.put("");
                }
            }
            Key::Letter('a') => self.select_all(),
            Key::Letter('c' | 'x') => {
                if a == b {
                    return (true, None);
                }
                let text = text_of(&u[a..b]);
                if key == Key::Letter('x') {
                    self.put("");
                }
                return (true, Some(text));
            }
            Key::Letter('z') if !shift => {
                if let Some((text, at)) = self.undo.pop() {
                    self.redo.push((std::mem::replace(&mut self.text, text), self.to));
                    (self.from, self.to) = (at, at);
                }
            }
            Key::Letter('y' | 'z') => {
                if let Some((text, at)) = self.redo.pop() {
                    self.undo.push((std::mem::replace(&mut self.text, text), self.to));
                    (self.from, self.to) = (at, at);
                }
            }
            _ => return (false, None),
        }
        (true, None)
    }
}

/// How a text field looks and what it takes.
#[derive(Debug, Clone, Copy)]
pub struct FieldLook<'a> {
    /// Its name for screen readers.
    pub name: &'a str,
    /// Shown while it is empty.
    pub placeholder: &'a str,
    /// Width in logical pixels.
    pub w: f32,
    /// Font.
    pub font: Font,
    /// As high as a small button, and without a line around it.
    pub small: bool,
    /// Longest text in characters.
    pub max: usize,
    /// A password: shows dots, tells screen readers no text, and nothing can be copied out of it.
    pub secret: bool,
    /// The value is not acceptable.
    pub invalid: bool,
    /// Cannot be used now.
    pub disabled: bool,
}

impl Ui {
    /// A one-line text field. Changes `text` while the user types and returns whether it did.
    pub fn text_field(&mut self, id: Id, text: &mut String, look: FieldLook<'_>) -> bool {
        let before = text.clone();
        let focused = self.focused(id) && !look.disabled;
        let (h, pad, radius) = if look.small {
            (theme::CONTROL_SM, 8.0, theme::RADIUS[0])
        } else {
            (theme::CONTROL, 10.0, theme::RADIUS[0])
        };
        let inner_w = look.w - 2.0 * pad;
        if focused && self.edit.as_ref().is_none_or(|e| e.id != id) {
            self.edit = Some(Edit::new(id, text, self.now()));
        }
        if focused {
            self.edit_input(id, look, pad, inner_w);
        }
        let mut shown = Vec::new();
        let mut shift = 0.0;
        if let Some(e) = self.edit.as_ref().filter(|e| focused && e.id == id) {
            text.clone_from(&e.text);
            let (from, to, since) = (e.from, e.to, e.since);
            shift = e.shift;
            let p = self
                .fonts
                .paragraph(&visible(text, look.secret), look.font, Wrap::No, 0.0);
            let caret = p.caret(to).0;
            // the caret stays in view
            shift = shift
                .min(caret)
                .max(caret - inner_w + 1.0)
                .min((p.w - inner_w + 1.0).max(0.0))
                .max(0.0);
            let line_h = look.font.line();
            for b in p.boxes(from.min(to), from.max(to)) {
                shown.push(rect(Rect::new(b.x - shift, 0.0, b.w, line_h), theme::SELECTION));
            }
            let age = self.now().saturating_duration_since(since);
            let blinks = self.active && age < BLINKS_FOR;
            if blinks {
                let half = (age.as_millis() / BLINK.as_millis()) as u32;
                self.wake_at(since + BLINK * (half + 1));
            }
            if self.active && (!blinks || (age.as_millis() / BLINK.as_millis()).is_multiple_of(2)) {
                let w = self.hair(1.0);
                shown.push(rect(Rect::new(caret - shift, 1.0, w, line_h - 2.0), theme::TEXT));
            }
            let at = self.rect(id).unwrap_or_default();
            if let Some(e) = &mut self.edit {
                e.shift = shift;
                e.caret = Rect::new(
                    at.x + pad + caret - shift,
                    at.y + (at.h - line_h) / 2.0,
                    1.0,
                    line_h,
                );
            }
        }
        let line = if look.invalid {
            theme::DANGER
        } else if look.disabled {
            theme::BORDER
        } else if self.hovered(id) && !focused {
            theme::TEXT_DISABLED
        } else if look.small {
            theme::RAISED
        } else {
            theme::BORDER_STRONG
        };
        let mut style = Style::row()
            .size(look.w, h)
            .pad2(pad, 0.0)
            .rigid()
            .radius(radius)
            .bg(theme::RAISED)
            .border(line)
            .hit();
        if look.small {
            style = style.ring_inside();
        }
        if !look.disabled {
            style = style.edit();
        }
        let seen = visible(text, look.secret);
        let role = if look.secret {
            Role::PasswordField
        } else {
            Role::TextField
        };
        let access = Access::new(role, look.name)
            .value(seen.as_str())
            .disabled(look.disabled);
        let (value, color) = if text.is_empty() {
            (look.placeholder, theme::TEXT_FAINT)
        } else if look.disabled {
            (seen.as_str(), theme::TEXT_DISABLED)
        } else if look.small && !focused {
            (seen.as_str(), theme::TEXT_MUTED)
        } else {
            (seen.as_str(), theme::TEXT)
        };
        self.told(id, style, access, |ui| {
            let view = Style::row()
                .size(inner_w - 2.0 * ui.hair(1.0), look.font.line())
                .clip();
            ui.boxed(view, |ui| {
                ui.draw(Id::NONE, Style::row().cover(), None, shown);
                ui.text_in(
                    Id::NONE,
                    Style::row().at(-shift, 0.0),
                    value,
                    look.font,
                    Wrap::No,
                    color,
                );
            });
        });
        *text != before
    }

    fn edit_input(&mut self, id: Id, look: FieldLook<'_>, pad: f32, inner_w: f32) {
        let drag = self.drag(id);
        let typed = self.typed(id);
        let key = self.key(id, |k, m| match k {
            Key::Left | Key::Right | Key::Home | Key::End | Key::Backspace | Key::Delete => true,
            Key::Letter('c' | 'x') if look.secret => false,
            Key::Letter(c) => m.ctrl && "acxyz".contains(c),
            _ => false,
        });
        if drag.is_none() && typed.is_none() && key.is_none() {
            return;
        }
        let Some(mut e) = self.edit.take() else {
            return;
        };
        e.since = self.now();
        if let Some(d) = drag {
            let p = self
                .fonts
                .paragraph(&visible(&e.text, look.secret), look.font, Wrap::No, 0.0);
            let at = p.position((d.x - pad).clamp(-1.0, inner_w + 1.0) + e.shift, 1.0);
            match (d.phase, d.clicks) {
                (Phase::Start, 2) => (e.from, e.to) = word_at(&units(&visible(&e.text, look.secret)), at),
                (Phase::Start, 3..) => (e.from, e.to) = (0, units(&e.text).len()),
                (Phase::Start, _) => e.go(at, d.mods.shift),
                (_, 1) => e.to = at,
                _ => {}
            }
        }
        if let Some(t) = typed {
            // one line: line breaks in pasted text become spaces
            let t: String = t
                .trim_end_matches(['\r', '\n'])
                .replace("\r\n", " ")
                .replace(['\r', '\n', '\t'], " ");
            let (a, b) = e.range();
            let kept = e.text.chars().count() - text_of(&units(&e.text)[a..b]).chars().count();
            let t: String = t.chars().take(look.max.saturating_sub(kept)).collect();
            if !t.is_empty() {
                e.put(&t);
            }
        }
        if let Some((k, m)) = key {
            let (_, copy) = e.key(k, m.shift, m.ctrl);
            if let Some(text) = copy {
                self.command(Command::Copy(text));
            }
        }
        self.edit = Some(e);
        self.refresh();
    }

    /// Forgets what is typed in the field, so that it shows its value again.
    pub fn reset_field(&mut self, id: Id) {
        if self.edit.as_ref().is_some_and(|e| e.id == id) {
            self.edit = None;
            self.refresh();
        }
    }

    /// Where the caret stands in the window, for input methods.
    pub fn caret(&self) -> Option<Rect> {
        self.edit.as_ref().map(|e| e.caret)
    }

    // ---- text that can only be read ---------------------------------------------------------------------------------

    /// Follows the pointer over the selectable text `id`.
    pub(crate) fn mark(&mut self, id: Id) {
        let Some(d) = self.drag(id) else {
            return;
        };
        let Some(Content::Text {
            text, laid: Some(p), ..
        }) = self.node(id).map(|n| &n.content)
        else {
            return;
        };
        let at = p.position(d.x, d.y);
        let (from, to) = match (d.phase, d.clicks) {
            (Phase::Start, 2) => word_at(&units(text), at),
            (Phase::Start, 3..) => (0, units(text).len()),
            (Phase::Start, _) => (at, at),
            (_, 1) => (self.marked.filter(|m| m.0 == id).map_or(at, |m| m.1), at),
            _ => return,
        };
        self.marked = Some((id, from, to));
    }

    /// Puts the selected text on the clipboard.
    pub(crate) fn copy_marked(&mut self) {
        let Some((id, a, b)) = self.marked.filter(|(_, a, b)| a != b) else {
            return;
        };
        let text = match self.node(id).map(|n| &n.content) {
            Some(Content::Text { text, .. }) => units(text),
            _ => return,
        };
        let (a, b) = (a.min(b).min(text.len()), a.max(b).min(text.len()));
        self.command(Command::Copy(text_of(&text[a..b])));
    }
}

fn rect(r: Rect, color: Color) -> Draw {
    Draw::Shape(r, 0.0, color, 0.0, Color::CLEAR, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str) -> Edit {
        let mut e = Edit::new(Id::NONE.with(1), text, Instant::now());
        e.go(units(text).len(), false);
        e
    }

    #[test]
    fn typing_replaces_the_selection_and_can_be_undone() {
        let mut e = edit("Evening");
        (e.from, e.to) = (0, 4);
        e.put("Morn");
        assert_eq!((e.text.as_str(), e.to), ("Morning", 4));
        e.key(Key::Letter('z'), false, true);
        assert_eq!(e.text, "Evening");
        e.key(Key::Letter('y'), false, true);
        assert_eq!(e.text, "Morning");
    }

    #[test]
    fn deleting_goes_by_character_and_by_word() {
        let mut e = edit("Movie night 🎬");
        e.key(Key::Backspace, false, false);
        assert_eq!(e.text, "Movie night ", "a pair goes at once");
        e.key(Key::Backspace, false, true);
        assert_eq!(e.text, "Movie ");
        e.key(Key::Home, false, false);
        e.key(Key::Delete, false, false);
        assert_eq!(e.text, "ovie ");
    }

    #[test]
    fn shift_selects_and_an_arrow_ends_the_selection() {
        let mut e = edit("one two");
        e.key(Key::Left, true, true);
        assert_eq!(e.range(), (4, 7));
        assert_eq!(e.key(Key::Letter('c'), false, true).1.as_deref(), Some("two"));
        e.key(Key::Left, false, false);
        assert_eq!(e.range(), (4, 4));
    }

    #[test]
    fn words_are_found_from_any_point_in_them() {
        let text = units("Room 2: desk");
        assert_eq!(word_at(&text, 2), (0, 4));
        assert_eq!(word_at(&text, 9), (8, 12));
        assert_eq!(word_at(&text, 12), (8, 12));
        assert_eq!(word_at(&[], 0), (0, 0));
        assert_eq!(word_starts("Room 2: desk"), [0, 5, 6, 8]);
    }
}
