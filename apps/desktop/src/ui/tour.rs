//! A walk through every view over the sample devices, without a window.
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

struct Tour {
    stage: Stage<App>,
    folder: Option<PathBuf>,
}

impl Tour {
    fn new(app: App) -> Self {
        let scale = std::env::var("CASECONTROL_SCALE").map_or(1.25, |s| s.parse().expect("a number"));
        Self {
            stage: Stage::new(app, crate::WINDOW.width, crate::WINDOW.most, scale),
            folder: std::env::var_os("CASECONTROL_PICTURES").map(PathBuf::from),
        }
    }

    /// Clicks what is called `name`. In a menu or in a view the same: what is on top is found first.
    fn click(&mut self, name: &str) -> &mut Self {
        self.stage.click(name);
        self
    }

    /// Moves the pointer to where nothing is.
    fn away(&mut self) -> &mut Self {
        self.stage.send(Event::Move(3.0, 3.0, Mods::default()));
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

    fn picture(&mut self, name: &str) -> &mut Self {
        self.stage.refresh();
        let picture = self.stage.picture();
        if let Some(folder) = &self.folder {
            std::fs::create_dir_all(folder).expect("the folder for the pictures");
            std::fs::write(folder.join(format!("{name}.bmp")), picture).expect("a picture");
        }
        self
    }

    /// A picture on a screen with less room.
    fn picture_in(&mut self, name: &str, most: f32) -> &mut Self {
        self.stage.resize(crate::WINDOW.width, most);
        self.picture(name);
        self.stage.resize(crate::WINDOW.width, crate::WINDOW.most);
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
fn everything_at_once_and_one_device() {
    let mut t = Tour::new(app());
    t.away().picture("home").picture_in("home-tight", 500.0);
    t.has("Everything").has("1 not started").lacks("Logitech");
    t.click("1 not started")
        .away()
        .picture("home-unfolded")
        .has("Logitech")
        .has("Device did not answer")
        .click("1 not started");

    t.click("Effect").picture("effects").has("Breathing").escape();
    t.click("Red").away().picture("home-red").has("Undo");
    t.click("Undo").away().lacks("Undo");
    t.stage.hover("Single LEDs of Keyboard");
    t.picture("home-hover").away();

    t.click("Keyboard").away().picture("home-keyboard");
    t.click("Mainboard").away().picture("home-board");
    t.click("Graphics card").away().picture("home-gpu");
    t.click("Mouse on").away().picture("home-mouse-off");
    t.click("Mouse on");
}

#[test]
fn a_device_is_left_alone_and_taken_back() {
    let mut t = Tour::new(app());
    t.stage.right_click("Mouse");
    t.picture("device-menu")
        .click("Leave this device alone")
        .away()
        .picture("left-alone")
        .has("Mouse");
    // it stays in place until the panel is opened again
    t.lacks("1 left alone, 1 not started");
    t.stage.app.stay.clear();
    t.stage.refresh();
    t.lacks("Mouse")
        .click("1 left alone, 1 not started")
        .away()
        .picture("left-alone-unfolded")
        .has("Mouse");
    t.click("Mouse on").has("1 not started").has("Mouse");

    t.stage.right_click("Everything");
    t.click("Release all devices").away().picture("released");
    t.click("Everything on").away().picture("taken-over");
}

#[test]
fn the_keyboard_reaches_everything() {
    let mut t = Tour::new(app());
    t.tab_to("Mouse").stage.key(Key::Menu);
    t.has("Leave this device alone").stage.key(Key::Escape);
    t.lacks("Leave this device alone");
    assert_eq!(t.stage.focus(), Some("Mouse"));
    t.stage.key(Key::Enter);
    assert!(t.stage.app.chosen.is_some());
    t.tab_to("Single LEDs of Mouse").stage.key(Key::Enter);
    t.has("Device info").stage.key(Key::Back);
    t.lacks("Device info");

    t.stage.key(Key::Digit(3));
    assert_eq!(t.stage.app.profiles.active.as_deref(), Some("Movie night"));
    t.stage.key(Key::Digit(9));
    assert_eq!(t.stage.app.profiles.active.as_deref(), Some("Movie night"));
    t.click("Everything").click("Green").has("Undo");
    t.stage.key_with(Key::Letter('z'), false, true);
    t.lacks("Undo");

    // a dialog has to be answered first
    t.stage.right_click("Movie night");
    t.click("Rename").stage.key(Key::Digit(1));
    assert_eq!(t.stage.app.profiles.active.as_deref(), Some("Movie night"));
    t.has("Rename profile").escape().lacks("Rename profile");
}

#[test]
fn single_leds_of_a_keyboard_a_board_and_a_graphics_card() {
    let mut t = Tour::new(app());
    t.click("Single LEDs of Keyboard")
        .away()
        .picture("leds-keyboard")
        .has("Click or drag to pick single LEDs");
    // a key of the row above the line about the selection
    let line = t
        .stage
        .place("Click or drag to pick single LEDs")
        .expect("the line");
    t.stage
        .click_at(line.x + 90.0, line.y - 50.0, cc_ui::ui::Button::Left);
    t.away().picture("leds-keyboard-one").has("1 of 67 LEDs");
    t.click("Whole device").has("Click or drag to pick single LEDs");
    t.stage.key(Key::Back);

    t.click("Single LEDs of Mainboard").away().picture("leds-board");
    t.click("Device info")
        .picture("device-info")
        .has("Firmware")
        .escape();
    t.click("More")
        .picture("device-more")
        .click("Save to device")
        .has("Save to device?");
    t.picture("save-dialog").escape().lacks("Save to device?");
    t.click("Back").click("Single LEDs of Graphics card");
    t.away().picture("leds-gpu").click("Back");
    t.click("Single LEDs of Speakers").away().picture("leds-speakers");
    t.click("Back")
        .click("Single LEDs of Mouse")
        .away()
        .picture("leds-mouse");
}

#[test]
fn profiles_and_effects() {
    let mut t = Tour::new(app());
    t.click("Movie night").away().picture("home-movie").has("Mixed");
    t.click("Mainboard")
        .away()
        .picture("home-breathing")
        .has("Speed")
        .click("Single LEDs of Mainboard")
        .away()
        .picture("leds-breathing");
    t.click("Back")
        .click("Speakers")
        .away()
        .picture("home-wave")
        .has("Direction");

    t.click("Movie night").picture("profile-menu").click("Rename");
    t.picture("rename-dialog").escape();
    t.click("Movie night")
        .click("Delete")
        .picture("delete-dialog")
        .has("Delete profile?");
    t.escape().lacks("Delete profile?").has("Movie night");
    t.click("New profile")
        .away()
        .picture("profile-new")
        .has("Profile 1");
}

#[test]
fn effects_of_casecontrol() {
    let mut t = Tour::new(app());
    for kind in cc_core::EffectKind::ALL {
        t.click("Effect").click(kind.name());
        t.away().picture(&format!("effect-{}", kind.name())).has("Speed");
    }
    t.click("Effect")
        .click("Wave")
        .click("Palette")
        .picture("palettes");
    t.click("Sunset").away().picture("effect-sunset").has("Runs over");
    t.picture_in("effect-tight", 620.0);
    t.click("Single LEDs of Keyboard").away().picture("leds-wave");
    t.lacks("Click or drag to pick single LEDs").click("Back");
    t.click("Mainboard").click("Effect").picture("effects-board");
    t.has("Built into the device")
        .picture_in("effects-board-tight", 620.0)
        .escape();
}

#[test]
fn programs_that_interfere() {
    let mut app = app();
    for entry in ["signalrgb", "openrgb"] {
        commands::set_dont_ask(&app.core.state, entry, false).expect("a setting");
    }
    app.devices_found();
    let mut t = Tour::new(app);
    // a start at which programs interfere opens the view by itself
    t.has("Programs that interfere").has("Not now");
    t.away().picture("programs");
    t.click("SignalRGB")
        .away()
        .picture("programs-open")
        .has("Start with Windows")
        .click("SignalRGB");
    t.click("Close")
        .picture("programs-close")
        .has("Keep it from starting with Windows")
        .escape();
    t.click("Close all and keep them off")
        .away()
        .picture("programs-done");
    t.lacks("Not now").click("Back").away().picture("home-after");
}

#[test]
fn a_suite_that_was_only_closed_comes_back() {
    let mut app = app();
    for (entry, quiet) in [("signalrgb", false), ("logitech_g_hub", true)] {
        commands::set_dont_ask(&app.core.state, entry, quiet).expect("a setting");
    }
    app.devices_found();
    let mut t = Tour::new(app);
    t.has("Close it and keep it off").click("Close");
    t.click("Keep it from starting with Windows").click("Close");
    t.away()
        .has("Closed SignalRGB.")
        .has("Keep it off")
        .picture("programs-later");
    t.click("Back").has("SignalRGB starts with Windows");
    t.click("SignalRGB starts with Windows")
        .click("Keep it off")
        .has("SignalRGB no longer starts with Windows.");
    t.click("Back").lacks("SignalRGB starts with Windows");
}

#[test]
fn the_settings() {
    let mut t = Tour::new(app());
    t.click("Settings")
        .away()
        .picture("settings")
        .has("Start with Windows");
    t.click("Home Assistant")
        .away()
        .picture("settings-home-assistant")
        .has("Where is your MQTT broker?")
        .click("Broker");
    // nobody listens at this port
    t.stage.type_text("127.0.0.1:1").key(Key::Enter);
    assert_eq!(
        t.stage.app.core.state.settings().home_assistant.address,
        "127.0.0.1:1"
    );
    t.click("User");
    t.stage.type_text("me");
    t.click("Password");
    t.stage.type_text("pw");
    t.away().picture("settings-home-assistant-password").lacks("pw");
    // leaving a field is enough
    t.click("Home Assistant").lacks("Password");
    let saved = t.stage.app.core.state.settings().home_assistant.clone();
    assert_eq!(
        (saved.enabled, saved.user.as_str(), saved.password.0.as_str()),
        (false, "me", "pw")
    );
    t.click("Advanced")
        .away()
        .picture("settings-advanced")
        .has("Frame rate");
    t.click("Advanced")
        .click("Colour for new devices")
        .picture("settings-colour");
    t.escape().has("Settings").escape().lacks("Settings and more");
    assert_eq!(t.stage.app.page, super::Page::Home);
}
