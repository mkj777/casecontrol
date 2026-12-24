//! A window that is only memory: drives an interface in tests and draws it into a picture.
//!
//! What a control is called is what a test clicks, and that name is also what a screen reader says.

use crate::canvas::Canvas;
use crate::geom::{IRect, Rect};
use crate::scene::Scene;
use crate::style::flag;
use crate::text::Fonts;
use crate::ui::{Button, Content, Event, Key, Mods, Ui, View};

/// An interface without a window.
#[derive(Debug)]
pub struct Stage<V> {
    /// The app.
    pub app: V,
    /// Its interface.
    pub ui: Ui,
    size: (i32, i32),
    px: Vec<u32>,
    scene: Scene,
}

impl<V: View> Stage<V> {
    /// Shows `app` in a window of `w` x `h` logical pixels at `scale`.
    pub fn new(app: V, w: f32, h: f32, scale: f32) -> Self {
        let fonts = Fonts::new(scale).expect("DirectWrite is part of Windows");
        let size = ((w * scale).round() as i32, (h * scale).round() as i32);
        let mut stage = Self {
            app,
            ui: Ui::new(fonts, w, h),
            size,
            px: vec![0; (size.0 * size.1) as usize],
            scene: Scene::default(),
        };
        stage.ui.resize(&mut stage.app, w, h);
        stage
    }

    /// Sends an input.
    pub fn send(&mut self, event: Event) -> &mut Self {
        self.ui.event(&mut self.app, event);
        self
    }

    /// Describes the window again, as after a change the app reported.
    pub fn refresh(&mut self) -> &mut Self {
        self.send(Event::Refresh)
    }

    fn find(&self, name: &str) -> Option<usize> {
        let named = |i: &usize| {
            let n = &self.ui.tree[*i];
            n.access.as_ref().is_some_and(|a| a.name == name)
                || matches!(&n.content, Content::Text { text, .. } if &**text == name)
        };
        let mut all = Vec::new();
        for &(root, _) in self.ui.roots.iter().rev() {
            self.collect(root, &mut all);
        }
        // something to click wins over a text that says the same
        let clickable = |i: &usize| self.ui.tree[*i].style.has(flag::CLICK | flag::DRAG);
        all.iter()
            .copied()
            .find(|i| named(i) && clickable(i))
            .or_else(|| all.iter().copied().find(named))
    }

    fn collect(&self, i: usize, out: &mut Vec<usize>) {
        out.push(i);
        for k in Ui::kids(&self.ui.tree, i) {
            self.collect(k, out);
        }
    }

    /// Where the thing called `name` is.
    pub fn place(&self, name: &str) -> Option<Rect> {
        self.find(name).map(|i| self.ui.tree[i].rect)
    }

    /// Whether something called `name`, or this text, is there.
    pub fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }

    fn middle(&self, name: &str) -> (f32, f32) {
        let Some(r) = self.place(name) else {
            panic!("nothing is called {name:?}; there are {:#?}", self.names());
        };
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// Moves the pointer onto `name`.
    pub fn hover(&mut self, name: &str) -> &mut Self {
        let (x, y) = self.middle(name);
        self.send(Event::Move(x, y, Mods::default()))
    }

    /// Clicks `name`.
    pub fn click(&mut self, name: &str) -> &mut Self {
        let (x, y) = self.middle(name);
        self.click_at(x, y, Button::Left)
    }

    /// Clicks `name` with the right button.
    pub fn right_click(&mut self, name: &str) -> &mut Self {
        let (x, y) = self.middle(name);
        self.click_at(x, y, Button::Right)
    }

    /// Clicks a point.
    pub fn click_at(&mut self, x: f32, y: f32, button: Button) -> &mut Self {
        self.send(Event::Move(x, y, Mods::default()));
        self.send(Event::Down(button, x, y, Mods::default(), 1));
        self.send(Event::Up(button, x, y, Mods::default()))
    }

    /// Drags from one point to another.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), mods: Mods) -> &mut Self {
        self.send(Event::Move(from.0, from.1, mods));
        self.send(Event::Down(Button::Left, from.0, from.1, mods, 1));
        self.send(Event::Move(to.0, to.1, mods));
        self.send(Event::Up(Button::Left, to.0, to.1, mods))
    }

    /// Presses a key.
    pub fn key(&mut self, key: Key) -> &mut Self {
        self.send(Event::Key(key, Mods::default()))
    }

    /// Presses a key with Shift or Ctrl.
    pub fn key_with(&mut self, key: Key, shift: bool, ctrl: bool) -> &mut Self {
        self.send(Event::Key(key, Mods { shift, ctrl }))
    }

    /// Types a text.
    pub fn type_text(&mut self, text: &str) -> &mut Self {
        for c in text.chars() {
            self.send(Event::Char(c));
        }
        self
    }

    /// The name of what has the keyboard focus.
    pub fn focus(&self) -> Option<&str> {
        let n = self.ui.node(self.ui.focus?)?;
        n.access.as_ref().map(|a| a.name.as_str())
    }

    /// Every text on screen, from top to bottom of the description.
    pub fn texts(&self) -> Vec<&str> {
        let mut all = Vec::new();
        for &(root, _) in &self.ui.roots {
            self.collect(root, &mut all);
        }
        all.into_iter()
            .filter_map(|i| match &self.ui.tree[i].content {
                Content::Text { text, .. } if !text.is_empty() => Some(&**text),
                _ => None,
            })
            .collect()
    }

    fn names(&self) -> Vec<&str> {
        let told = self.ui.tree.iter().filter_map(|n| n.access.as_ref());
        told.map(|a| a.name.as_str()).filter(|n| !n.is_empty()).collect()
    }

    /// Paints what changed and returns the parts that did.
    pub fn paint(&mut self) -> Vec<IRect> {
        let scene = self.ui.scene(self.size.0, self.size.1);
        let changed = scene.changes(&self.scene);
        let mut canvas = Canvas::new(&mut self.px, self.size.0 as usize, self.size.0, self.size.1);
        scene.paint(&mut canvas, &mut self.ui.fonts, &changed);
        self.scene = scene;
        changed
    }

    /// The painted window as the bytes of a BMP file.
    pub fn picture(&mut self) -> Vec<u8> {
        self.paint();
        let (w, h) = self.size;
        let len = self.px.len() * 4;
        let mut out = Vec::with_capacity(54 + len);
        out.extend(b"BM");
        for v in [
            54 + len as u32,
            0,
            54,
            40,
            w as u32,
            h.wrapping_neg() as u32,
            0x20_0001,
            0,
            len as u32,
            0,
            0,
            0,
            0,
        ] {
            out.extend(v.to_le_bytes());
        }
        for p in &self.px {
            out.extend((p | 0xFF00_0000).to_le_bytes());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons;
    use crate::style::{Align, Style};
    use crate::theme;
    use crate::ui::{Command, Id, Place};
    use crate::widgets::{self as w, Entry, IconButton, NumberField, Slider};

    #[derive(Debug, Default)]
    struct Demo {
        clicks: u32,
        on: bool,
        level: f32,
        saved: Vec<f32>,
        rate: i64,
        name: String,
        picked: usize,
        ask: bool,
        answer: Option<bool>,
        chosen: Option<usize>,
    }

    impl View for Demo {
        fn view(&mut self, ui: &mut Ui) {
            let page = ui.id("page");
            ui.named(
                page,
                Style::col()
                    .fill()
                    .scroll()
                    .pad(20.0)
                    .gap(10.0)
                    .align(Align::Start),
                |ui| {
                    if w::Button::new("Count").show(ui) {
                        self.clicks += 1;
                    }
                    ui.text(&format!("{} clicks", self.clicks), theme::MD, theme::TEXT);
                    w::Button::new("Off").disabled(true).show(ui);
                    if let Some(on) = w::switch(ui, "Start with Windows", "", self.on, false) {
                        self.on = on;
                    }
                    let slider = Slider {
                        name: "Level",
                        value: self.level,
                        min: 0.0,
                        max: 100.0,
                        step: 1.0,
                        disabled: false,
                    };
                    if let Some(s) = slider.show(ui, Style::row().w(216.0)) {
                        self.level = s.value;
                        if s.done {
                            self.saved.push(s.value);
                        }
                    }
                    let rate = NumberField {
                        name: "Rate",
                        value: self.rate,
                        min: 1,
                        max: 60,
                        disabled: false,
                    };
                    if let Some(v) = rate.show(ui) {
                        self.rate = v;
                    }
                    let field = ui.id("Name");
                    let look = crate::field::FieldLook {
                        name: "Name",
                        placeholder: "Profile name",
                        w: 200.0,
                        font: theme::MD,
                        max: 8,
                        invalid: false,
                        disabled: false,
                    };
                    ui.text_field(field, &mut self.name, look);
                    if let Some(i) = w::select(
                        ui,
                        "Mode",
                        &[("Static", false), ("Wave", false), ("Off", true)],
                        self.picked,
                        None,
                        false,
                    ) {
                        self.picked = i;
                    }
                    let more = ui.id("More");
                    if IconButton::new("More", &icons::ELLIPSIS).show(ui) {
                        ui.open(more, None, true);
                    }
                    let entries = [
                        Entry::new("Rename"),
                        Entry::new("Delete").disabled(true, "The last one"),
                        Entry::new("Copy"),
                    ];
                    if let Some(i) = w::menu(
                        ui,
                        more,
                        "More",
                        Place::Below(more, Align::Start, 4.0),
                        0.0,
                        &entries,
                    ) {
                        self.chosen = Some(i);
                        self.ask = i == 0;
                    }
                    for i in 0..30 {
                        ui.text(&format!("Line {i}"), theme::MD, theme::TEXT);
                    }
                },
            );
            if self.ask
                && let Some(yes) = w::confirm(ui, "Rename?", &["It gets a new name."], "Rename", false, false)
            {
                self.answer = Some(yes);
                self.ask = false;
            }
        }
    }

    fn stage() -> Stage<Demo> {
        Stage::new(
            Demo {
                rate: 60,
                ..Demo::default()
            },
            600.0,
            400.0,
            1.25,
        )
    }

    #[test]
    fn a_click_reaches_the_app_and_shows_at_once() {
        let mut s = stage();
        s.click("Count").click("Count");
        assert_eq!(s.app.clicks, 2);
        assert!(s.has("2 clicks"));
        s.click("Off");
        assert_eq!(s.app.clicks, 2);
    }

    #[test]
    fn a_press_that_leaves_the_button_is_no_click() {
        let mut s = stage();
        let r = s.place("Count").expect("the button");
        s.drag((r.x + 5.0, r.y + 5.0), (500.0, 300.0), Mods::default());
        assert_eq!(s.app.clicks, 0);
    }

    #[test]
    fn the_keyboard_reaches_every_control_and_works_it() {
        let mut s = stage();
        let mut seen = Vec::new();
        for _ in 0..7 {
            s.key(Key::Tab);
            seen.push(s.focus().unwrap_or_default().to_owned());
        }
        assert_eq!(
            seen,
            [
                "Count",
                "Start with Windows",
                "Level",
                "Rate",
                "Name",
                "Mode",
                "More"
            ]
        );
        s.key(Key::Tab).key(Key::Enter);
        assert_eq!(s.app.clicks, 1, "Tab goes around");
        s.key(Key::Tab).key(Key::Space);
        assert!(s.app.on);
        s.key_with(Key::Tab, true, false);
        assert_eq!(s.focus(), Some("Count"));
    }

    #[test]
    fn a_slider_moves_live_and_ends_with_a_final_value() {
        let mut s = stage();
        let r = s.place("Level").expect("the slider");
        let y = r.y + r.h / 2.0;
        // the thumb is 16 wide: 200 pixels are 100 steps
        s.drag((r.x + 8.0, y), (r.x + 108.0, y), Mods::default());
        assert_eq!((s.app.level, s.app.saved.as_slice()), (50.0, [50.0].as_slice()));
        s.key(Key::Right).key(Key::PageUp).key(Key::End);
        assert_eq!(s.app.saved, [50.0, 51.0, 61.0, 100.0]);
    }

    #[test]
    fn a_number_is_taken_with_enter_and_by_leaving_and_kept_in_range() {
        let mut s = stage();
        s.click("Rate");
        s.key_with(Key::Letter('a'), false, true).type_text("30");
        assert_eq!(s.app.rate, 60, "not while typing");
        s.key(Key::Enter);
        assert_eq!(s.app.rate, 30);
        s.key_with(Key::Letter('a'), false, true)
            .type_text("99")
            .key(Key::Tab);
        assert_eq!(s.app.rate, 60);
        s.click("Rate")
            .key_with(Key::Letter('a'), false, true)
            .type_text("x")
            .key(Key::Tab);
        assert_eq!(s.app.rate, 60);
        s.click("Rate").key(Key::Down);
        assert_eq!(s.app.rate, 59);
        assert!(s.has("59"));
    }

    #[test]
    fn a_text_field_takes_text_up_to_its_limit() {
        let mut s = stage();
        assert!(s.has("Profile name"));
        s.click("Name").type_text("Evening");
        assert_eq!(s.app.name, "Evening");
        s.send(Event::Paste("s are long\r\n".into()));
        assert_eq!(s.app.name, "Evenings");
        s.key_with(Key::Letter('a'), false, true)
            .key_with(Key::Letter('x'), false, true);
        assert_eq!(s.app.name, "");
        assert_eq!(s.ui.take_commands(), [Command::Copy("Evenings".into())]);
    }

    #[test]
    fn a_menu_opens_with_the_first_entry_and_wraps_around() {
        let mut s = stage();
        s.click("More");
        assert_eq!(s.focus(), Some("Rename"));
        s.key(Key::Up);
        assert_eq!(s.focus(), Some("Copy"), "over the disabled one, around the end");
        s.key(Key::Enter);
        assert_eq!(s.app.chosen, Some(2));
        assert!(!s.has("Copy"));
        assert_eq!(s.focus(), Some("More"));
    }

    #[test]
    fn a_menu_closes_with_escape_tab_an_outside_click_and_its_button() {
        let mut s = stage();
        for close in 0..4 {
            s.click("More");
            assert!(s.has("Copy"), "{close}");
            match close {
                0 => s.key(Key::Escape),
                1 => s.key(Key::Tab),
                2 => s.click_at(500.0, 380.0, Button::Left),
                _ => s.click("More"),
            };
            assert!(!s.has("Copy"), "{close}");
        }
        assert_eq!(s.app.chosen, None);
    }

    #[test]
    fn a_disabled_entry_cannot_be_chosen() {
        let mut s = stage();
        s.click("More").click("Delete");
        assert_eq!(s.app.chosen, None);
        assert!(s.has("Delete"), "the menu stays open");
    }

    #[test]
    fn a_dialog_holds_the_focus_and_gives_it_back() {
        let mut s = stage();
        s.click("More").click("Rename");
        assert_eq!(s.focus(), Some("Cancel"), "the safe answer first");
        s.key(Key::Tab);
        assert_eq!(s.focus(), Some("Rename"));
        s.key(Key::Tab);
        assert_eq!(s.focus(), Some("Cancel"));
        s.click("Count");
        assert_eq!(s.app.clicks, 0, "the page below is out of reach");
        assert_eq!(s.app.answer, Some(false), "a click beside the dialog cancels");
        assert_eq!(s.focus(), Some("More"));
        s.click("More").click("Rename").key(Key::Escape);
        assert_eq!(s.app.answer, Some(false));
        s.click("More").click("Rename").click("Rename");
        assert_eq!(s.app.answer, Some(true));
    }

    #[test]
    fn a_choice_opens_below_its_field_with_the_options() {
        let mut s = stage();
        s.click("Mode").click("Wave");
        assert_eq!(s.app.picked, 1);
        let mut s = stage();
        s.click("Mode").click("Off");
        assert_eq!(s.app.picked, 0);
    }

    #[test]
    fn the_wheel_and_the_keys_scroll_and_tab_brings_things_into_view() {
        let mut s = stage();
        let top = |s: &Stage<Demo>| s.place("Count").map_or(0.0, |r| r.y);
        assert_eq!(top(&s), 20.0);
        s.send(Event::Wheel(300.0, 200.0, -1.0));
        assert_eq!(top(&s), -80.0);
        s.key(Key::End);
        assert!(s.place("Line 29").is_some_and(|r| r.bottom() < 400.0));
        s.key(Key::Tab);
        assert!((0.0..100.0).contains(&top(&s)));
    }

    #[test]
    fn only_what_changed_is_painted() {
        let mut s = stage();
        assert_eq!(s.paint(), vec![IRect::new(0, 0, 750, 500)]);
        s.refresh();
        assert!(s.paint().is_empty());
        s.hover("Count");
        let changed = s.paint();
        let area: i32 = changed.iter().map(|r| r.w() * r.h()).sum();
        assert!(area > 0 && area < 750 * 500 / 8, "{changed:?}");
    }

    #[test]
    fn an_empty_window_does_not_ask_to_be_woken() {
        let mut s = stage();
        assert_eq!(s.ui.next_wake(), None);
        s.hover("More");
        assert!(s.ui.next_wake().is_some(), "for the name of the button");
        s.send(Event::Leave);
        assert_eq!(s.ui.next_wake(), None);
    }

    #[test]
    fn boxes_without_a_name_do_not_take_ids() {
        let mut ids = Vec::new();
        let mut app = |ui: &mut Ui| {
            ids.push(ui.id("x"));
            ui.boxed(Style::row(), |ui| ids.push(ui.id("x")));
            let named = ui.id("box");
            ui.named(named, Style::row(), |ui| ids.push(ui.id("x")));
        };
        let mut ui = Ui::new(Fonts::new(1.0).expect("DirectWrite"), 10.0, 10.0);
        ui.resize(&mut app, 10.0, 10.0);
        assert_eq!(ids[0], ids[1]);
        assert_ne!(ids[0], ids[2]);
        assert_ne!(ids[0], Id::NONE);
    }
}
