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
    /// Size of the picture in device pixels.
    size: (i32, i32),
    px: Vec<u32>,
    scene: Scene,
}

impl<V: View> Stage<V> {
    /// Shows `app` in a window `w` logical pixels wide and at most `most` high, at `scale`. Like the real one it gets
    /// as high as the page asks for.
    pub fn new(app: V, w: f32, most: f32, scale: f32) -> Self {
        let fonts = Fonts::new(scale).expect("DirectWrite is part of Windows");
        let mut stage = Self {
            app,
            ui: Ui::new(fonts, w, most),
            size: (0, 0),
            px: Vec::new(),
            scene: Scene::default(),
        };
        stage.ui.resize(&mut stage.app, w, most);
        stage
    }

    /// Gives the window another width and greatest height.
    pub fn resize(&mut self, w: f32, most: f32) -> &mut Self {
        self.ui.resize(&mut self.app, w, most);
        self
    }

    /// Sends an input.
    pub fn send(&mut self, event: Event) -> &mut Self {
        self.ui.event(&mut self.app, event);
        self
    }

    /// Ends what is under way, as when the window goes.
    pub fn finish(&mut self) -> &mut Self {
        self.ui.finish(&mut self.app);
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

    /// The middle of what is called `name`, scrolled into view.
    fn middle(&mut self, name: &str) -> (f32, f32) {
        let Some(i) = self.find(name) else {
            panic!("nothing is called {name:?}; there are {:#?}", self.names());
        };
        let middle = |r: Rect| (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let n = &self.ui.tree[i];
        let at = middle(n.rect);
        if n.clip.contains(at.0, at.1) {
            return at;
        }
        self.ui.show_at(i);
        self.refresh();
        self.place(name).map_or(at, middle)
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
        if self.size != self.ui.pixels() {
            self.size = self.ui.pixels();
            self.px = vec![0; (self.size.0 * self.size.1) as usize];
        }
        let scene = self.ui.scene(self.size.0, self.size.1);
        let changed = scene.changes(&self.scene);
        let stride = self.size.0 as usize;
        for &part in &changed {
            let first = part.t as usize * stride + part.l as usize;
            let mut canvas = Canvas::new(&mut self.px[first..], stride, part);
            scene.paint(&mut canvas, &mut self.ui.fonts);
        }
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
                        small: false,
                        max: 8,
                        invalid: false,
                        secret: false,
                        disabled: false,
                    };
                    ui.text_field(field, &mut self.name, look);
                    if let Some(i) = w::select(
                        ui,
                        "Mode",
                        &[("Static", false), ("Wave", false), ("Off", true)],
                        self.picked,
                        Align::Start,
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
    fn a_drag_that_is_cut_off_ends_with_its_last_value() {
        let mut s = stage();
        let r = s.place("Level").expect("the slider");
        let (x, y, none) = (r.x + 8.0, r.y + r.h / 2.0, Mods::default());
        s.send(Event::Move(x, y, none))
            .send(Event::Down(Button::Left, x, y, none, 1))
            .send(Event::Move(x + 50.0, y, none));
        assert_eq!((s.app.level, s.app.saved.len()), (25.0, 0), "still held");
        // another window took the mouse
        s.send(Event::Cancel);
        assert_eq!(s.app.saved, [25.0]);
    }

    #[test]
    fn the_right_button_does_not_take_a_drag_away() {
        let mut s = stage();
        let r = s.place("Level").expect("the slider");
        let (x, y, none) = (r.x + 8.0, r.y + r.h / 2.0, Mods::default());
        s.send(Event::Move(x, y, none))
            .send(Event::Down(Button::Left, x, y, none, 1))
            .send(Event::Move(x + 50.0, y, none))
            .send(Event::Down(Button::Right, x + 50.0, y, none, 1))
            .send(Event::Up(Button::Right, x + 50.0, y, none))
            .send(Event::Move(x + 100.0, y, none));
        assert_eq!((s.app.level, s.app.saved.len()), (50.0, 0), "still held");
        s.send(Event::Up(Button::Left, x + 100.0, y, none));
        assert_eq!(s.app.saved, [50.0], "and it has an end");
    }

    #[test]
    fn what_is_under_way_when_the_window_goes_is_not_lost() {
        let mut s = stage();
        let r = s.place("Level").expect("the slider");
        let (x, y, none) = (r.x + 8.0, r.y + r.h / 2.0, Mods::default());
        s.send(Event::Move(x, y, none))
            .send(Event::Down(Button::Left, x, y, none, 1))
            .send(Event::Move(x + 50.0, y, none))
            .finish();
        assert_eq!(s.app.saved, [25.0]);
        s.send(Event::Up(Button::Left, x + 50.0, y, none));
        s.click("Rate");
        s.key_with(Key::Letter('a'), false, true).type_text("30").finish();
        assert_eq!(s.app.rate, 30);
        s.finish();
        assert_eq!((s.app.rate, s.app.saved.len()), (30, 1), "nothing is under way");
    }

    #[test]
    fn a_control_that_is_out_of_order_for_a_moment_keeps_the_focus() {
        #[derive(Default)]
        struct Page {
            saving: bool,
            on: bool,
            rate: i64,
            changes: u32,
        }
        impl View for Page {
            fn view(&mut self, ui: &mut Ui) {
                ui.named(ui.id("page"), Style::col().fill().scroll(), |ui| {
                    w::Button::new("Before").show(ui);
                    if let Some(on) = w::switch(ui, "Start with Windows", "", self.on, self.saving) {
                        (self.on, self.saving) = (on, true);
                        self.changes += 1;
                    }
                    let rate = NumberField {
                        name: "Rate",
                        value: self.rate,
                        min: 1,
                        max: 60,
                        disabled: self.saving,
                    };
                    if let Some(v) = rate.show(ui) {
                        (self.rate, self.saving) = (v, true);
                        self.changes += 1;
                    }
                    w::Button::new("After").show(ui);
                    ui.space(0.0, 900.0);
                });
            }
        }
        let page = Page {
            rate: 1,
            ..Page::default()
        };
        let mut s = Stage::new(page, 400.0, 300.0, 1.0);
        s.key(Key::Tab).key(Key::Tab).key(Key::Space);
        assert!(s.app.on && s.app.saving);
        let at = s.place("Before");
        s.key(Key::Space).key(Key::Enter);
        assert_eq!(
            (s.app.changes, s.place("Before")),
            (1, at),
            "neither a click nor a scroll"
        );
        assert_eq!(s.focus(), Some("Start with Windows"));
        s.app.saving = false;
        s.refresh().key(Key::Space);
        assert_eq!((s.app.on, s.app.changes), (false, 2));
        // from there the keyboard goes on, past what is out of order as well
        s.key(Key::Tab);
        assert_eq!(s.focus(), Some("After"));
        s.app.saving = false;
        s.click("Rate").key(Key::Up);
        assert_eq!((s.app.rate, s.app.changes), (2, 3));
        s.key(Key::Up).type_text("5");
        assert_eq!((s.app.rate, s.app.changes), (2, 3), "it takes nothing now");
        s.app.saving = false;
        s.refresh().type_text("5").key(Key::Enter);
        assert_eq!(s.app.rate, 5, "and is ready to type again");
    }

    #[test]
    fn a_page_that_was_left_begins_at_its_top_again() {
        struct Pages(u32);
        impl View for Pages {
            fn view(&mut self, ui: &mut Ui) {
                let page = ui.id(self.0);
                ui.named(page, Style::col().fill().scroll(), |ui| {
                    ui.boxed(Style::row().h(900.0), |_| ());
                });
            }
        }
        let mut s = Stage::new(Pages(0), 300.0, 300.0, 1.0);
        s.send(Event::Wheel(9.0, 9.0, -2.0));
        assert_eq!(s.ui.scrolls[0].1.y, 200.0);
        s.app.0 = 1;
        s.refresh();
        s.app.0 = 0;
        s.refresh();
        assert_eq!((s.ui.scrolls.len(), s.ui.scrolls[0].1.y), (1, 0.0));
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
    fn text_without_a_focus_is_gone() {
        let mut s = stage();
        assert_eq!(s.focus(), None);
        s.send(Event::Paste("late".into())).type_text("too");
        s.click("Name");
        assert_eq!(s.app.name, "");
        assert_eq!(s.ui.typing(s.ui.focus.expect("the field")).as_deref(), Some(""));
    }

    #[test]
    fn the_space_that_opens_a_field_is_not_typed_into_it() {
        let mut name = String::from("Evening");
        let look = crate::field::FieldLook {
            name: "Name",
            placeholder: "",
            w: 200.0,
            font: theme::MD,
            small: false,
            max: 60,
            invalid: false,
            secret: false,
            disabled: false,
        };
        let page = move |ui: &mut Ui| {
            let field = ui.id("field");
            if w::Button::new("Rename").show(ui) {
                ui.set_focus(field);
            }
            ui.text_field(field, &mut name, look);
        };
        let mut s = Stage::new(page, 400.0, 200.0, 1.0);
        // Windows sends the key and then the character, that again and again while the key is held down
        s.key(Key::Tab).key(Key::Space).type_text("   ");
        let typing = |s: &Stage<_>| s.ui.focus.and_then(|f| s.ui.typing(f));
        assert_eq!(typing(&s).as_deref(), Some("Evening"));
        s.key(Key::Space).type_text(" ");
        assert_eq!(typing(&s).as_deref(), Some(" "), "the next one is meant");
    }

    #[test]
    fn the_pointer_and_the_arrow_keys_move_one_highlight() {
        let mut s = stage();
        s.click("More").hover("Copy");
        assert_eq!(s.focus(), Some("Copy"));
        s.key(Key::Down);
        assert_eq!(s.focus(), Some("Rename"));
        let r = s.place("Copy").expect("the entry");
        let (x, y) = (r.x + r.w / 2.0 + 1.0, r.y + r.h / 2.0);
        s.send(Event::Move(x, y, Mods::default()));
        assert_eq!(s.focus(), Some("Copy"), "a small move takes it back");
        s.key(Key::Up);
        assert_eq!(s.focus(), Some("Rename"), "and the keys go on from there");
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

    /// A panel: a bar on top that stays, content of some height, and a dialog.
    #[derive(Default)]
    struct Panel {
        rows: f32,
        level: u8,
        ask: bool,
    }

    impl View for Panel {
        fn view(&mut self, ui: &mut Ui) {
            ui.boxed(Style::row().h(40.0).rigid(), |ui| w::title(ui, "Panel"));
            ui.named(ui.id("rows"), Style::col().fill().scroll(), |ui| {
                ui.space(0.0, self.rows);
                let bar = w::Dimmer {
                    name: "Brightness",
                    percent: self.level,
                    w: 300.0,
                    disabled: false,
                };
                if let Some(s) = bar.show(ui) {
                    self.level = s.value as u8;
                    self.rows = s.value;
                }
            });
            if self.ask {
                w::confirm(ui, "Delete?", &["It is gone then."], "Delete", true, false);
            }
        }
    }

    fn panel(rows: f32) -> Stage<Panel> {
        let app = Panel {
            rows,
            ..Panel::default()
        };
        Stage::new(app, 300.0, 400.0, 1.0)
    }

    #[test]
    fn the_window_is_as_high_as_what_it_shows() {
        let mut s = panel(100.0);
        assert_eq!(s.ui.size(), (300.0, 180.0));
        s.app.rows = 200.0;
        assert_eq!(s.refresh().ui.size(), (300.0, 280.0));
        s.app.rows = 10.0;
        assert_eq!(s.refresh().ui.size(), (300.0, 90.0));
        let picture = |s: &mut Stage<Panel>| {
            s.paint();
            s.size
        };
        assert_eq!(picture(&mut s), (300, 90));
    }

    #[test]
    fn what_does_not_fit_on_the_screen_scrolls_between_what_stays() {
        let mut s = panel(1000.0);
        assert_eq!(s.ui.size(), (300.0, 400.0));
        s.send(Event::Move(20.0, 200.0, Mods::default()));
        s.send(Event::Wheel(20.0, 200.0, -100.0));
        let bar = s.place("Brightness").expect("the bar");
        assert_eq!((bar.y, bar.h), (360.0, 40.0));
        assert_eq!(s.place("Panel").expect("the title").y, 10.0);
    }

    #[test]
    fn the_window_keeps_its_height_while_something_is_dragged() {
        let mut s = panel(0.0);
        let (none, y) = (Mods::default(), 60.0);
        s.send(Event::Move(30.0, y, none))
            .send(Event::Down(Button::Left, 30.0, y, none, 1))
            .send(Event::Move(150.0, 60.0, none));
        assert_eq!((s.app.level, s.app.rows), (50, 50.0));
        assert_eq!(s.ui.size().1, 80.0, "the bar would run away from the pointer");
        s.send(Event::Up(Button::Left, 150.0, 60.0, none));
        assert_eq!(s.ui.size().1, 130.0);
    }

    #[test]
    fn a_dialog_makes_the_window_as_high_as_it_needs() {
        let mut s = panel(0.0);
        s.app.ask = true;
        s.refresh();
        let (dialog, size) = (s.place("Delete?").expect("the dialog"), s.ui.size());
        assert!(size.1 > 120.0, "{size:?}");
        assert!(
            dialog.y >= 16.0 && dialog.bottom() <= size.1 - 16.0,
            "{dialog:?} {size:?}"
        );
        s.app.ask = false;
        assert_eq!(s.refresh().ui.size().1, 80.0);
    }

    #[test]
    fn the_wheel_and_the_keys_change_a_brightness() {
        let mut s = panel(1000.0);
        s.app.level = 50;
        for (notches, level) in [(1.0, 55), (-20.0, 0)] {
            let (x, y) = s.middle("Brightness");
            s.hover("Brightness").send(Event::Wheel(x, y, notches));
            assert_eq!(s.app.level, level, "the page would scroll otherwise");
        }
        s.key(Key::Tab).key(Key::Right).key(Key::PageUp);
        assert_eq!(s.app.level, 11);
    }

    #[test]
    fn digits_are_keys_unless_text_is_typed() {
        #[derive(Default)]
        struct Page {
            text: String,
            seen: Vec<u8>,
        }
        impl View for Page {
            fn view(&mut self, ui: &mut Ui) {
                ui.any_key(|k, _| {
                    let Key::Digit(n) = k else { return false };
                    self.seen.push(n);
                    true
                });
                let look = crate::field::FieldLook {
                    name: "Name",
                    placeholder: "",
                    w: 200.0,
                    font: theme::MD,
                    small: true,
                    max: 8,
                    invalid: false,
                    secret: false,
                    disabled: false,
                };
                ui.text_field(ui.id("Name"), &mut self.text, look);
            }
        }
        let mut s = Stage::new(Page::default(), 300.0, 200.0, 1.0);
        s.key(Key::Digit(3));
        s.click("Name").key(Key::Digit(4)).type_text("4");
        assert_eq!(
            (s.app.seen.as_slice(), s.app.text.as_str()),
            ([3].as_slice(), "4")
        );
        assert_eq!(s.place("Name").expect("the field").h, theme::CONTROL_SM);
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
