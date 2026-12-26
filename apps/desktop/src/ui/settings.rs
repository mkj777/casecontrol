//! The Settings page. Every change is saved and applied at once.
//!
//! "Apply colours before sign-in" and "Save colours to the devices" ask for permission or write to devices, which can
//! take long, so each of them is only out of order while it is itself at work (ADR 0001 #42).

use cc_ui::style::{Align, Style};
use cc_ui::theme::{self, MD, SM};
use cc_ui::ui::Ui;
use cc_ui::widgets::{self as w, Button, NumberField, Slider, Tone};

use super::App;
use super::model::family_label;
use super::parts::{self, hidden_title};
use crate::commands;
use crate::core::Exit;
use crate::prefs::{SettingsPatch, SettingsView};
use crate::state::AppState;
use crate::updater::{InstallOutcome, UpdateStatus};

/// Widest a row with a label on the left and a control on the right gets.
const ROW: f32 = 640.0;

const RATE_HINT: &str = "How often per second a device gets new colours while you edit, 1 to 60.";

/// The state of the page.
#[derive(Debug, Default)]
pub struct Settings {
    view: Option<SettingsView>,
    error: Option<String>,
    /// A change is being saved.
    saving: bool,
    /// The two switches that work on their own.
    before_sign_in: bool,
    to_devices: bool,
    /// The frame rate while its slider is dragged.
    rate: Option<i64>,
    update_error: Option<String>,
    installing: bool,
}

/// A switch with a command of its own.
#[derive(Debug, Clone, Copy)]
enum Own {
    BeforeSignIn,
    ToDevices,
}

impl App {
    /// Opens the page with what is stored.
    pub(super) fn open_settings(&mut self) {
        (self.settings.error, self.settings.update_error) = (None, None);
        self.read_settings();
    }

    /// Reads the settings again.
    pub(super) fn read_settings(&mut self) {
        self.settings.view = Some(commands::settings_view(&self.core.state));
    }

    /// Saves a change. The page shows it at once, and what is really stored when it is done.
    fn change_settings(&mut self, patch: SettingsPatch) {
        self.settings.saving = true;
        self.settings.error = None;
        self.core.job(
            "cc-settings",
            move |core| commands::set_settings(&core.state, &patch),
            |app, saved| {
                app.settings.saving = false;
                app.settings.rate = None;
                app.settings.error = saved.err();
                app.read_settings();
                app.read_devices();
            },
        );
    }

    fn flip(&mut self, which: Own, on: bool) {
        self.settings.error = None;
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
                app.settings.error = done.err();
                app.read_settings();
            },
        );
    }

    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        hidden_title(ui, "Settings");
        let saving_fails = self.settings.view.as_ref().and_then(|v| v.save_error.clone());
        let error = self
            .settings
            .error
            .clone()
            .filter(|e| Some(e) != saving_fails.as_ref());
        let messages: Vec<_> = parts::error(&saving_fails)
            .into_iter()
            .chain(parts::error(&error))
            .collect();
        parts::messages(ui, &messages);
        ui.boxed(Style::col().gap(56.0), |ui| {
            if let Some(view) = self.settings.view.clone() {
                self.stored(ui, view);
            }
            group(ui, "About", |ui| self.about(ui));
        });
    }

    fn stored(&mut self, ui: &mut Ui, mut view: SettingsView) {
        let fixed = view.save_error.is_some();
        let off = self.settings.saving || fixed;
        let mut patch = None;
        group(ui, "Startup", |ui| {
            if let Some(on) = w::switch(ui, "Start with Windows", "", view.autostart, off) {
                view.autostart = on;
                patch = Some(SettingsPatch {
                    autostart: Some(on),
                    ..SettingsPatch::default()
                });
            }
            if let Some(on) = w::switch(ui, "Start minimized", "", view.start_minimized, off) {
                view.start_minimized = on;
                patch = Some(SettingsPatch {
                    start_minimized: Some(on),
                    ..SettingsPatch::default()
                });
            }
            let hint = "Needs administrator rights to turn on or off.";
            let busy = self.settings.before_sign_in || fixed;
            let on = view.apply_before_sign_in;
            if let Some(on) = w::switch(ui, "Apply colours before sign-in", hint, on, busy) {
                self.flip(Own::BeforeSignIn, on);
            }
        });
        group(ui, "Hardware", |ui| {
            let on = view.keep_colors_on_sign_out;
            if let Some(on) = w::switch(ui, "Keep colours when signing out", "", on, off) {
                view.keep_colors_on_sign_out = on;
                patch = Some(SettingsPatch {
                    keep_colors_on_sign_out: Some(on),
                    ..SettingsPatch::default()
                });
            }
            ui.boxed(Style::col().gap(8.0).max_w(ROW), |ui| {
                let hint = "Devices that can store lighting show it from power-on. Writes their memory at most once \
                            per session.";
                let busy = self.settings.to_devices || fixed;
                if let Some(on) = w::switch(ui, "Save colours to the devices", hint, view.save_to_devices, busy) {
                    self.flip(Own::ToDevices, on);
                }
                if let Some(note) = &view.save_to_devices_note {
                    ui.text_select("save note", note, SM, theme::TEXT_MUTED);
                }
            });
        });
        group(ui, "Updates", |ui| {
            if let Some(rate) = self.frame_rate(ui, view.frame_rate, off) {
                view.frame_rate = rate;
                patch = Some(SettingsPatch {
                    frame_rate: Some(rate),
                    ..SettingsPatch::default()
                });
            }
        });
        group(ui, "Device detectors", |ui| {
            for (family, on) in &mut view.detectors {
                if let Some(to) = w::switch(ui, family_label(family), "", *on, off) {
                    *on = to;
                    let detectors = [(family.clone(), to)].into();
                    patch = Some(SettingsPatch {
                        detectors: Some(detectors),
                        ..SettingsPatch::default()
                    });
                }
            }
        });
        if let Some(patch) = patch {
            self.settings.view = Some(view);
            self.change_settings(patch);
        }
    }

    /// A slider and a field for the same number. Returns a new one once it is settled.
    fn frame_rate(&mut self, ui: &mut Ui, now: u32, off: bool) -> Option<u32> {
        const NAME: &str = "Frame rate";
        let mut out = None;
        ui.boxed(Style::col().gap(8.0).max_w(ROW), |ui| {
            ui.text(NAME, MD, theme::TEXT_MUTED);
            ui.boxed(Style::row().gap(12.0), |ui| {
                let shown = self.settings.rate.unwrap_or(now.into());
                let slide = Slider {
                    name: NAME,
                    value: shown as f32,
                    min: 1.0,
                    max: 60.0,
                    step: 1.0,
                    disabled: off,
                }
                .show(ui, Style::row().w(320.0));
                if let Some(s) = slide {
                    self.settings.rate = Some(s.value as i64);
                    out = s.done.then_some(s.value as i64);
                }
                let typed = ui.boxed(Style::row(), |ui| {
                    NumberField {
                        name: "Frames per second",
                        value: self.settings.rate.unwrap_or(now.into()),
                        min: 1,
                        max: 60,
                        disabled: off,
                    }
                    .show(ui)
                });
                out = typed.or(out);
            });
            ui.text_wrap(RATE_HINT, SM, theme::TEXT_MUTED);
        });
        let out = out?;
        self.settings.rate = Some(out);
        let rate = u32::try_from(out).unwrap_or(1);
        if rate == now {
            self.settings.rate = None;
            return None;
        }
        Some(rate)
    }

    fn about(&mut self, ui: &mut Ui) {
        let status = self.update.status.clone();
        let line = match &status {
            UpdateStatus::Disabled { reason } => reason.clone(),
            UpdateStatus::Idle => "Not checked yet".to_owned(),
            UpdateStatus::Checking => "Checking for updates…".to_owned(),
            UpdateStatus::UpToDate => "Up to date".to_owned(),
            UpdateStatus::Downloading { version } => format!("Downloading version {version}…"),
            UpdateStatus::Ready { version } => format!("Version {version} is ready"),
            UpdateStatus::Installing { version } => format!("Installing version {version}…"),
            UpdateStatus::Failed { error } => format!("Update failed: {error}"),
        };
        w::pairs(
            ui,
            MD,
            &["Name", "Version", "Build", "Updates"],
            |ui, i| match i {
                0 => ui.text_wrap("CaseControl", MD, theme::TEXT),
                1 => ui.text_wrap(super::VERSION, MD, theme::TEXT),
                2 => {
                    let build = if cfg!(debug_assertions) {
                        "debug"
                    } else {
                        "release"
                    };
                    ui.text_wrap(build, MD, theme::TEXT);
                }
                _ if matches!(status, UpdateStatus::Failed { .. }) => {
                    ui.text_select("update failed", &line, MD, theme::TEXT);
                }
                _ => ui.text_wrap(&line, MD, theme::TEXT),
            },
        );
        if let Some(error) = &self.settings.update_error {
            w::notice(ui, Tone::Error, error, &[]);
        }
        let why_off = match &status {
            UpdateStatus::Disabled { reason } => Some(reason.as_str()),
            _ => None,
        };
        let installing = self.settings.installing || matches!(status, UpdateStatus::Installing { .. });
        let busy = installing || matches!(status, UpdateStatus::Checking | UpdateStatus::Downloading { .. });
        ui.boxed(Style::row().gap(16.0), |ui| {
            let label = match status {
                UpdateStatus::Checking => "Checking…",
                UpdateStatus::Downloading { .. } => "Downloading…",
                _ => "Check for updates",
            };
            let id = ui.id("check for updates");
            let check = Button::new(label).key(id).disabled(busy || why_off.is_some());
            if check.show(ui) {
                self.settings.update_error = None;
                self.check_for_updates();
            }
            if let Some(reason) = why_off {
                ui.tooltip(id, reason, Align::Start);
            }
            let label = if installing { "Installing…" } else { "Update now" };
            let ready = self.update.pending.is_some() && why_off.is_none() && !busy;
            if Button::new(label)
                .key(ui.id("update now"))
                .disabled(!ready)
                .show(ui)
            {
                self.update_now();
            }
        });
    }

    /// Checks the downloaded update again; if it can be installed, the app ends for it.
    fn update_now(&mut self) {
        self.settings.update_error = None;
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
                    app.settings.update_error = Some(refusal(why));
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

fn group(ui: &mut Ui, name: &str, f: impl FnOnce(&mut Ui)) {
    ui.boxed(Style::col().gap(16.0), |ui| {
        w::heading(ui, name);
        f(ui);
    });
}
