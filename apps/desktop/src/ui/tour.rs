//! A walk through every page over the sample devices, without a window.
//!
//! With `CASECONTROL_PICTURES=<folder>` it leaves a picture of every stop there, as BMP files; that is how the pictures
//! for a pull request are made (`.claude/skills/verify/SKILL.md`). `CASECONTROL_SCALE` sets the scale of the screen; 1.25
//! is the usual one.

use std::path::PathBuf;

use cc_ui::stage::Stage;
use cc_ui::ui::{Event, Key, Mods};

use super::App;
use super::tests::app;
use crate::commands;

/// The usual size of the window.
const SIZE: (f32, f32) = (1100.0, 720.0);

struct Tour {
    stage: Stage<App>,
    folder: Option<PathBuf>,
}

impl Tour {
    fn new(app: App) -> Self {
        let scale = std::env::var("CASECONTROL_SCALE").map_or(1.25, |s| s.parse().expect("a number"));
        Self {
            stage: Stage::new(app, SIZE.0, SIZE.1, scale),
            folder: std::env::var_os("CASECONTROL_PICTURES").map(PathBuf::from),
        }
    }

    /// Clicks what is called `name`. In a menu or on a page the same: what is on top is found first.
    fn click(&mut self, name: &str) -> &mut Self {
        self.stage.click(name);
        self
    }

    /// Moves the pointer to where nothing is.
    fn away(&mut self) -> &mut Self {
        self.stage.send(Event::Move(600.0, 5.0, Mods::default()));
        self
    }

    fn escape(&mut self) -> &mut Self {
        self.stage.key(Key::Escape);
        self.away()
    }

    /// Goes with Tab to the control called `name`.
    #[track_caller]
    fn tab_to(&mut self, name: &str) -> &mut Self {
        for _ in 0..200 {
            if self.stage.key(Key::Tab).focus() == Some(name) {
                return self;
            }
        }
        panic!("Tab never reaches {name:?}");
    }

    /// Takes a picture in a window of the usual width and `h` high.
    fn picture(&mut self, name: &str, h: f32) -> &mut Self {
        self.picture_of(name, SIZE.0, h)
    }

    /// Takes a picture in a window of `w` x `h`.
    fn picture_of(&mut self, name: &str, w: f32, h: f32) -> &mut Self {
        self.stage.resize(w, h);
        self.stage.refresh();
        let picture = self.stage.picture();
        if let Some(folder) = &self.folder {
            std::fs::create_dir_all(folder).expect("the folder for the pictures");
            std::fs::write(folder.join(format!("{name}.bmp")), picture).expect("a picture");
        }
        self.stage.resize(SIZE.0, SIZE.1);
        self
    }

    #[track_caller]
    fn has(&mut self, name: &str) -> &mut Self {
        assert!(
            self.stage.has(name),
            "{name:?} is missing in {:#?}",
            self.stage.texts()
        );
        self
    }

    #[track_caller]
    fn lacks(&mut self, name: &str) -> &mut Self {
        assert!(
            !self.stage.has(name),
            "{name:?} is there: {:#?}",
            self.stage.texts()
        );
        self
    }
}

#[test]
fn the_lighting_page_and_its_menus() {
    let mut t = Tour::new(app());
    t.away()
        .picture("lighting", 720.0)
        .picture("lighting-tall", 1300.0);
    t.has("Found but not started").has("Logitech");
    t.click("Profile: Evening")
        .picture("profile-menu", 720.0)
        .has("Movie night")
        .escape();
    t.click("Fallback colour")
        .picture("fallback-popover", 720.0)
        .escape();
    t.stage.hover("Help");
    t.picture("help-tooltip", 720.0).away();

    t.stage.right_click("G502 LIGHTSPEED");
    t.picture("device-context-menu", 720.0)
        .click("Hide device")
        .away();
    t.picture("toast-or-hidden", 720.0)
        .has("Device released")
        .lacks("G502 LIGHTSPEED");
    t.click("Show hidden")
        .away()
        .picture("lighting-hidden", 1300.0)
        .has("G502 LIGHTSPEED");
    t.stage.right_click("G502 LIGHTSPEED");
    t.click("Unhide device")
        .click("Show hidden")
        .has("G502 LIGHTSPEED");

    t.click("Take over all")
        .has("Release all")
        .click("Release all")
        .has("Take over all");
    t.has("5 devices released").away().picture("released", 1300.0);
    // the smallest window, and a wide one
    t.picture_of("lighting-small", 860.0, 560.0)
        .picture_of("lighting-wide", 2048.0, 1100.0);
}

#[test]
fn the_keyboard_opens_menus_and_pages() {
    let mut t = Tour::new(app());
    t.tab_to("G502 LIGHTSPEED").stage.key(Key::Menu);
    t.has("Hide device").stage.key(Key::Escape);
    t.lacks("Hide device");
    assert_eq!(t.stage.focus(), Some("G502 LIGHTSPEED"));
    t.stage.key(Key::Enter);
    t.has("Whole device").stage.key(Key::Back);
    t.lacks("Whole device").stage.key(Key::Forward);
    t.has("Whole device");

    // a dialog has to be answered first
    t.click("Lighting").click("Profile: Evening").click("Rename");
    t.stage.key(Key::Back);
    t.has("Rename profile").escape().has("Rescan");
}

#[test]
fn a_keyboard_a_board_and_a_graphics_card() {
    let mut t = Tour::new(app());
    t.click("Wooting 60HE")
        .away()
        .picture("dev-keyboard", 900.0)
        .has("Whole device");
    let key = t.stage.place("Keyboard").expect("the zone");
    // the second key of the second row
    let at = (key.x + 60.0, key.y + 36.0 + 60.0);
    t.stage.click_at(at.0, at.1, cc_ui::ui::Button::Left);
    t.away().picture("dev-keyboard-one", 900.0).has("1 LED selected");
    t.stage.send(Event::Move(at.0 + 40.0, at.1, Mods::default()));
    t.picture("dev-key-tooltip", 720.0).away();
    t.click("Custom colour")
        .away()
        .picture("dev-picker", 900.0)
        .click("Select all")
        .has("67 LEDs selected");
    t.click("Lighting").lacks("Whole device");

    t.click("MSI MPG X670E CARBON WIFI")
        .away()
        .picture("dev-board", 1100.0)
        .has("LED count");
    t.click("Device info")
        .picture("dev-info", 720.0)
        .has("Firmware")
        .escape();
    t.click("More actions")
        .picture("dev-actions", 720.0)
        .click("Save to device")
        .has("Save to device?");
    t.picture("dev-save-dialog", 720.0)
        .escape()
        .lacks("Save to device?");
    t.click("Lighting")
        .click("NVIDIA GeForce RTX 4080")
        .away()
        .picture("dev-gpu", 900.0);
    t.lacks("Whole device");
}

#[test]
fn a_profile_with_hardware_modes_and_the_dialogs_about_profiles() {
    let mut t = Tour::new(app());
    t.click("Profile: Evening")
        .click("Movie night")
        .has("Profile: Movie night");
    t.away().picture("lighting-movie", 1300.0);
    t.click("MSI MPG X670E CARBON WIFI")
        .away()
        .picture("dev-board-breathing", 1100.0)
        .has("Breathing");
    t.click("Lighting")
        .click("G560 Gaming Speaker")
        .away()
        .picture("dev-speakers-wave", 900.0);
    t.has("Color Wave").has("Direction").click("Lighting");

    t.click("Profile: Movie night")
        .click("Rename")
        .picture("rename-dialog", 720.0)
        .escape();
    t.click("Profile: Movie night")
        .click("Delete")
        .picture("delete-dialog", 720.0)
        .has("Delete profile?");
    t.escape().lacks("Delete profile?").has("Profile: Movie night");
}

#[test]
fn the_conflicts_and_ending_a_program() {
    let mut t = Tour::new(app());
    t.click("Conflicts").away().picture("conflicts", 1000.0);
    for group in ["High", "Medium", "Info", "Not running"] {
        t.has(group);
    }
    t.click("Show details")
        .away()
        .picture("conflicts-open", 1300.0)
        .has("Starts with Windows");
    t.click("Hide details")
        .click("More actions")
        .picture("conflicts-actions", 720.0)
        .escape();
    t.stage.hover("End process SignalRgb.exe");
    t.picture("conflicts-hover", 720.0)
        .click("End process SignalRgb.exe")
        .has("End process?");
    t.away()
        .picture("conflicts-confirm", 720.0)
        .click("End process")
        .lacks("End process?");
    t.has("Ended SignalRgb.exe")
        .away()
        .picture("conflicts-done", 1000.0);
}

#[test]
fn the_settings_and_the_dialog_at_the_start() {
    let mut t = Tour::new(app());
    t.click("Settings")
        .away()
        .picture("settings", 1300.0)
        .has("Start with Windows")
        .has("About");

    let mut app = app();
    for entry in ["signalrgb", "openrgb"] {
        commands::set_dont_ask(&app.core.state, entry, false).expect("a setting");
    }
    app.devices_found();
    let mut t = Tour::new(app);
    t.has("Close other RGB programs?")
        .away()
        .picture("startup-dialog", 720.0);
    // with nothing ticked there is nothing to do
    let ticks = ["Close now", "Turn off autostart"];
    while t.stage.key(Key::Tab).focus() != Some("Not now") {
        if t.stage.focus().is_some_and(|f| ticks.contains(&f)) {
            t.stage.key(Key::Space);
        }
    }
    t.click("Proceed").has("Close other RGB programs?");
    t.click(ticks[0])
        .click("Proceed")
        .has("Done. The programs are closed as chosen.");
    t.click("Done").lacks("Other RGB programs");
}
