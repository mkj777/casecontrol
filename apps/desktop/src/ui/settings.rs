//! The settings (ADR 0001 #42, #50). Every change is saved and applied at once.
//!
//! "Apply colours before sign-in" and "Save colours to the devices" ask for permission or write to devices, which can take
//! long, so each of them is only out of order while it is itself at work.

use cc_config::{HomeAssistant, Secret};
use cc_core::Rgb;
use cc_ui::field::FieldLook;
use cc_ui::icons;
use cc_ui::style::Style;
use cc_ui::theme::{self, SM};
use cc_ui::ui::{Access, Key, Role, Ui};
use cc_ui::widgets::{self as w, Button, NumberField, Tone};

use super::home::{GAP, SIDE};
use super::model::family_label;
use super::parts::header;
use super::picker::{Picker, color_button};
use super::{App, Page};
use crate::commands;
use crate::core::Exit;
use crate::house::Status;
use crate::prefs::{SettingsPatch, SettingsView};
use crate::state::AppState;
use crate::updater::{InstallOutcome, UpdateStatus};

/// The state of the view.
#[derive(Debug, Default)]
pub struct Settings {
    view: Option<SettingsView>,
    /// A change is being saved.
    saving: bool,
    /// The two switches that work on their own. Windows may be asking for permission meanwhile.
    pub before_sign_in: bool,
    to_devices: bool,
    /// The colour for new devices while it is picked, until it is saved.
    new_color: Option<Rgb>,
    picker: Picker,
    /// What is rarely needed is shown.
    advanced: bool,
    installing: bool,
}

/// A switch with a command of its own.
#[derive(Debug, Clone, Copy)]
enum Own {
    BeforeSignIn,
    ToDevices,
}

impl App {
    /// Opens the view with what is stored.
    pub(super) fn open_settings(&mut self) {
        self.settings.advanced = false;
        self.read_settings();
    }

    /// Reads the settings again.
    pub(super) fn read_settings(&mut self) {
        self.settings.view = Some(commands::settings_view(&self.core.state));
    }

    /// Saves a change. The view shows it at once, and what is really stored when it is done.
    fn change_settings(&mut self, patch: SettingsPatch) {
        self.settings.saving = true;
        self.error = None;
        self.core.job(
            "cc-settings",
            move |core| commands::set_settings(&core.state, &patch),
            |app, saved| {
                app.settings.saving = false;
                app.error = saved.err();
                app.read_settings();
                app.read_devices();
            },
        );
    }

    fn flip(&mut self, which: Own, on: bool) {
        self.error = None;
        *self.settings.busy(which) = true;
        let run = match which {
            Own::BeforeSignIn => commands::set_apply_before_sign_in,
            Own::ToDevices => AppState::set_save_to_devices,
        };
        self.core.job(
            "cc-settings",
            move |core| run(&core.state, on),
            move |app, done| {
                *app.settings.busy(which) = false;
                app.error = done.err();
                app.read_settings();
            },
        );
    }

    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        ui.boxed(Style::col().rigid().gap(GAP).pads(SIDE, SIDE, SIDE, 0.0), |ui| {
            header(self, ui, "Settings", |_, _| {});
        });
        let list = Style::col().fill().scroll().gap(GAP).pads(SIDE, GAP, SIDE, SIDE);
        ui.named(ui.id(("settings", self.visits)), list, |ui| {
            let fails = self.settings.view.as_ref().and_then(|v| v.save_error.clone());
            if let Some(error) = &fails {
                w::notice(ui, Tone::Error, error, &[]);
            }
            // the same error twice says nothing more
            if self.error == fails {
                self.error = None;
            }
            self.messages(ui);
            if let Some(view) = self.settings.view.clone() {
                self.stored(ui, view);
            }
            self.version(ui);
        });
    }

    fn stored(&mut self, ui: &mut Ui, mut view: SettingsView) {
        let fixed = view.save_error.is_some();
        let off = self.settings.saving || fixed;
        let mut patch = SettingsPatch::default();
        if let Some(on) = w::switch(ui, "Start with Windows", "", view.autostart, off) {
            (view.autostart, patch.autostart) = (on, Some(on));
        }
        if let Some(on) = w::switch(
            ui,
            "Start in the notification area",
            "",
            view.start_minimized,
            off,
        ) {
            (view.start_minimized, patch.start_minimized) = (on, Some(on));
        }
        let busy = self.settings.before_sign_in || fixed;
        let hint = "Windows asks for permission once.";
        if let Some(on) = w::switch(
            ui,
            "Apply colours before sign-in",
            hint,
            view.apply_before_sign_in,
            busy,
        ) {
            self.flip(Own::BeforeSignIn, on);
        }
        let on = view.keep_colors_on_sign_out;
        if let Some(on) = w::switch(ui, "Keep colours when signing out", "", on, off) {
            (view.keep_colors_on_sign_out, patch.keep_colors_on_sign_out) = (on, Some(on));
        }
        ui.boxed(Style::col().gap(4.0), |ui| {
            let busy = self.settings.to_devices || fixed;
            let hint = "They light up from power-on, even without CaseControl.";
            if let Some(on) = w::switch(
                ui,
                "Save colours to the devices",
                hint,
                view.save_to_devices,
                busy,
            ) {
                self.flip(Own::ToDevices, on);
            }
            if let Some(note) = &view.save_to_devices_note {
                ui.text_select("save note", note, SM, theme::TEXT_MUTED);
            }
        });
        self.new_device_color(ui, fixed);
        self.home_assistant(ui, fixed);
        self.found_devices(ui);
        self.programs_line(ui);
        self.advanced(ui, &mut view, &mut patch, off);
        if patch != SettingsPatch::default() {
            self.settings.view = Some(view);
            self.change_settings(patch);
        }
    }

    /// The colour a device gets that nothing else is known for (ADR 0001 #37).
    fn new_device_color(&mut self, ui: &mut Ui, off: bool) {
        let state = &self.core.state;
        let now = self.settings.new_color.unwrap_or(state.settings().default_color);
        let picker = &mut self.settings.picker;
        let picked = line(ui, "Colour for new devices", "", |ui| {
            color_button(ui, picker, "Colour for new devices", now, off)
        });
        let Some(picked) = picked else {
            return;
        };
        self.error = None;
        self.settings.new_color = Some(picked.color);
        commands::set_default_color(state, picked.color);
        if picked.done {
            self.core.job(
                "cc-settings",
                move |core| commands::save_default_color(&core.state, picked.color),
                |app, saved| {
                    app.settings.new_color = None;
                    app.error = saved.err();
                },
            );
        }
    }

    /// The connection to Home Assistant (ADR 0001 #53): a switch, and while it is on where the broker is.
    fn home_assistant(&mut self, ui: &mut Ui, off: bool) {
        let now = self.core.state.settings().home_assistant.clone();
        let mut to = now.clone();
        ui.boxed(Style::col().gap(GAP), |ui| {
            let hint = match self.core.house.status() {
                Status::Off => "Every device becomes a lamp there, through an MQTT broker.".to_owned(),
                Status::NoAddress => "Where is your MQTT broker?".to_owned(),
                Status::Connecting => "Connecting…".to_owned(),
                Status::Connected => "Connected".to_owned(),
                Status::Failed(why) => format!("Not connected: {why}. Trying again…"),
            };
            if let Some(on) = w::switch(ui, "Home Assistant", &hint, now.enabled, off) {
                to.enabled = on;
            }
            if !now.enabled {
                return;
            }
            let inner = Style::col()
                .gap(GAP)
                .pads(12.0, 0.0, 0.0, 0.0)
                .line_left(theme::BORDER_STRONG);
            ui.boxed(inner, |ui| {
                if let Some(text) = field(ui, "Broker", "homeassistant.local", &now.address, false, off) {
                    to.address = text;
                    // the password is for the broker it was entered for
                    if !now.address.is_empty() {
                        to.password = Secret::default();
                    }
                }
                if let Some(text) = field(ui, "User", "None", &now.user, false, off) {
                    to.user = text;
                }
                // what is stored is not shown again; a new one replaces it
                let stored = if now.password.0.is_empty() {
                    "None"
                } else {
                    "Stored"
                };
                if let Some(text) = field(ui, "Password", stored, "", true, off) {
                    to.password = Secret(text);
                }
            });
        });
        if to != now {
            self.change_home_assistant(to);
        }
    }

    fn change_home_assistant(&mut self, to: HomeAssistant) {
        self.error = None;
        self.core.job(
            "cc-settings",
            move |core| commands::set_home_assistant(&core.state, to),
            |app, saved| match saved {
                Ok(()) => app.start_house(),
                Err(err) => app.error = Some(err),
            },
        );
    }

    fn found_devices(&mut self, ui: &mut Ui) {
        let list = self.devices.clone();
        let alone = list
            .devices
            .iter()
            .filter(|d| self.is_hidden(&d.description.info.id))
            .count();
        let mut text = match (self.found && !self.scanning, list.devices.len()) {
            (false, _) => "Looking…".to_owned(),
            (_, n) => format!("{n} found"),
        };
        if alone > 0 {
            text += &format!(", {alone} left alone");
        }
        if !list.failures.is_empty() {
            text += &format!(", {} not started", list.failures.len());
        }
        line(ui, "Devices", &text, |ui| self.look_again(ui));
    }

    fn programs_line(&mut self, ui: &mut Ui) {
        let text = self
            .interfering()
            .map_or_else(|| "None interferes".to_owned(), |(text, _)| text);
        line(ui, "Other lighting software", &text, |ui| {
            if Button::new("Show").small().show(ui) {
                self.go = Some(Page::Programs);
            }
        });
    }

    /// What is rarely needed, folded.
    fn advanced(&mut self, ui: &mut Ui, view: &mut SettingsView, patch: &mut SettingsPatch, off: bool) {
        let id = ui.id("advanced");
        if ui.clicked(id) {
            self.settings.advanced = !self.settings.advanced;
        }
        let open = self.settings.advanced;
        let access = Access::new(Role::Button, "Advanced").expanded(open);
        let style = Style::row().gap(16.0).radius(6.0).click().focus();
        ui.told(id, style, access, |ui| {
            w::labels(ui, "Advanced", "Frame rate, kinds of devices", false);
            let icon = if open {
                &icons::CHEVRON_UP
            } else {
                &icons::CHEVRON_DOWN
            };
            let color = if ui.hovered(id) {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            };
            ui.icon(icon, theme::ICON, color);
        });
        if !open {
            return;
        }
        let inner = Style::col()
            .gap(GAP)
            .pads(12.0, 0.0, 0.0, 0.0)
            .line_left(theme::BORDER_STRONG);
        ui.boxed(inner, |ui| {
            let hint = "How often per second a device gets new colours while you change them.";
            let rate = line(ui, "Frame rate", hint, |ui| {
                NumberField {
                    name: "Frame rate",
                    value: view.frame_rate.into(),
                    min: 1,
                    max: 60,
                    disabled: off,
                }
                .show(ui)
            });
            if let Some(rate) = rate.and_then(|r| u32::try_from(r).ok()) {
                (view.frame_rate, patch.frame_rate) = (rate, Some(rate));
            }
            w::caption(ui, "Look for");
            for (family, on) in &mut view.detectors {
                if let Some(to) = w::switch(ui, family_label(family), "", *on, off) {
                    *on = to;
                    patch.detectors = Some([(family.clone(), to)].into());
                }
            }
        });
    }

    fn version(&mut self, ui: &mut Ui) {
        let status = self.update.status.clone();
        let text = match &status {
            UpdateStatus::Disabled { reason } => reason.clone(),
            UpdateStatus::Idle => "Not checked for updates yet".to_owned(),
            UpdateStatus::Checking => "Checking for updates…".to_owned(),
            UpdateStatus::UpToDate => "Up to date".to_owned(),
            UpdateStatus::Downloading { version } => format!("Downloading version {version}…"),
            UpdateStatus::Ready { version } => format!("Version {version} is ready"),
            UpdateStatus::Installing { version } => format!("Installing version {version}…"),
            UpdateStatus::Failed { error } => format!("Update failed: {error}"),
        };
        let build = if cfg!(debug_assertions) { " (debug)" } else { "" };
        let name = format!("Version {}{build}", super::VERSION);
        let off = matches!(status, UpdateStatus::Disabled { .. });
        let installing = self.settings.installing || matches!(status, UpdateStatus::Installing { .. });
        let busy = installing || matches!(status, UpdateStatus::Checking | UpdateStatus::Downloading { .. });
        line(ui, &name, &text, |ui| {
            if off {
                return;
            }
            if self.update.pending.is_some() {
                let label = if installing { "Installing…" } else { "Update now" };
                let button = Button::new(label).key(ui.id("update now")).small().primary();
                if button.disabled(busy).show(ui) {
                    self.update_now();
                }
            } else {
                let check = Button::new("Check").key(ui.id("check for updates")).small();
                if check.disabled(busy).show(ui) {
                    self.error = None;
                    self.check_for_updates();
                }
            }
        });
    }

    /// Checks the downloaded update again; if it can be installed, the app ends for it.
    fn update_now(&mut self) {
        self.error = None;
        self.settings.installing = true;
        self.core.job(
            "cc-update",
            |core| core.updater.prepare_install(),
            |app, ready| match ready {
                Ok(()) => {
                    app.core.set_exit(Exit::Update);
                    app.quit();
                }
                Err(why) => {
                    app.settings.installing = false;
                    app.error = Some(refusal(why));
                }
            },
        );
    }
}

impl Settings {
    fn busy(&mut self, which: Own) -> &mut bool {
        match which {
            Own::BeforeSignIn => &mut self.before_sign_in,
            Own::ToDevices => &mut self.to_devices,
        }
    }
}

/// Why "Update now" did nothing.
fn refusal(why: InstallOutcome) -> String {
    match why {
        InstallOutcome::Busy => "An update check is running. Try again when it has finished.".to_owned(),
        InstallOutcome::Stale => {
            "The downloaded update is not newer than this version; it was removed.".to_owned()
        }
        InstallOutcome::Discarded(err) => {
            format!("The downloaded update could not be verified and was removed: {err}")
        }
        InstallOutcome::Failed(err) => format!("The update could not be installed: {err}"),
        InstallOutcome::Disabled | InstallOutcome::NothingPending | InstallOutcome::Installing(_) => {
            "No update is ready to install.".to_owned()
        }
    }
}

/// A line with a text field that stands on `stored`. Returns another text once the user is done with it.
fn field(
    ui: &mut Ui,
    name: &str,
    placeholder: &str,
    stored: &str,
    secret: bool,
    disabled: bool,
) -> Option<String> {
    line(ui, name, "", |ui| {
        let id = ui.id(name);
        let done = if ui.key(id, |k, _| k == Key::Enter).is_some() {
            let typed = ui.typing(id);
            ui.reset_field(id);
            typed
        } else {
            ui.left_text(id)
        };
        let done = done
            // spaces may be part of a password
            .map(|t| if secret { t } else { t.trim().to_owned() })
            .filter(|t| t != stored && !disabled);
        let mut text = done.clone().unwrap_or_else(|| stored.to_owned());
        let look = FieldLook {
            name,
            placeholder,
            w: 180.0,
            font: SM,
            small: true,
            max: 200,
            invalid: false,
            secret,
            disabled,
        };
        ui.text_field(id, &mut text, look);
        done
    })
}

/// A label, smaller below it what there is to know, and a control at the right.
fn line<R>(ui: &mut Ui, label: &str, hint: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.boxed(Style::row().gap(16.0).min_h(theme::CONTROL_SM), |ui| {
        w::labels(ui, label, hint, false);
        ui.boxed(Style::row().rigid(), f)
    })
}
