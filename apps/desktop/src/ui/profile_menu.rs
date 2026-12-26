//! The profiles in the toolbar of the Lighting page (ADR 0001 #40). One profile is always active and takes every
//! change, so there is nothing to save: the menu switches, and creates, duplicates, renames and deletes.

use cc_ui::field::FieldLook;
use cc_ui::style::Align;
use cc_ui::theme::{self, MD};
use cc_ui::ui::{Key, Place, Role, Ui};
use cc_ui::widgets::{self as w, Button, Entry, Tone};

use super::App;
use crate::commands;
use crate::profiles::same_name;
use crate::state::AppState;

/// Longest name of a profile in characters.
const NAME_MAX: usize = 64;

/// A dialog about a profile.
#[derive(Debug)]
enum Asking {
    Rename { from: String, to: String },
    Delete(String),
}

/// The state of the menu and its dialogs.
#[derive(Debug, Default)]
pub struct ProfileMenu {
    /// A change is being made.
    busy: bool,
    asking: Option<Asking>,
    /// Why renaming failed; the dialog stays open with it.
    rename_error: Option<String>,
}

/// Switches to profile `name`. Waits for the devices.
pub fn switch_to(state: &AppState, name: &str) -> Result<(), String> {
    let report = commands::apply_profile(state, name)?;
    if report.failed.is_empty() {
        return Ok(());
    }
    let failed: Vec<_> = report
        .failed
        .iter()
        .map(|f| format!("{}: {}", f.id, f.error))
        .collect();
    Err(format!("Some devices could not be set. {}", failed.join("; ")))
}

impl App {
    /// Changes something about the profiles and reads them again. An error shows on the Lighting page.
    fn change_profiles(&mut self, change: impl FnOnce(&AppState) -> Result<(), String> + Send + 'static) {
        self.profile_menu.busy = true;
        self.lighting.error = None;
        self.core.job(
            "cc-profile",
            move |core| change(&core.state),
            |app, done| {
                app.profile_menu.busy = false;
                app.profile_menu.asking = None;
                app.lighting.error = done.err();
                app.read_profiles();
                app.read_devices();
            },
        );
    }

    /// The button with the active profile's name, its menu and its dialogs.
    pub(super) fn profile_menu(&mut self, ui: &mut Ui, disabled: bool) {
        let active = self.profiles.active.clone();
        let label = active.as_deref().unwrap_or("Profile");
        let name = format!("Profile: {}", active.as_deref().unwrap_or("none"));
        let id = ui.id("profile");
        let button = Button::new(label)
            .key(id)
            .opens(ui.is_open(id), &name)
            .disabled(disabled || self.profile_menu.busy);
        if button.show(ui) {
            ui.open(id, None, true);
        }
        let names = self.profiles.names.clone();
        let is_active = |n: &str| active.as_deref().is_some_and(|a| same_name(a, n));
        let last = names.len() <= 1;
        let mut entries: Vec<_> = names
            .iter()
            .map(|n| Entry::new(n).checked(is_active(n)))
            .collect();
        entries.extend([
            Entry::new("New profile").line(),
            Entry::new("Duplicate").disabled(active.is_none(), ""),
            Entry::new("Rename").disabled(active.is_none(), ""),
            Entry::new("Delete").disabled(
                active.is_none() || last,
                if last {
                    "The last profile cannot be deleted."
                } else {
                    ""
                },
            ),
        ]);
        let place = Place::Below(id, Align::Start, 4.0);
        if let Some(i) = w::menu(ui, id, "Profiles", place, 0.0, &entries) {
            match (names.get(i), i.wrapping_sub(names.len()), active.clone()) {
                (Some(to), ..) if is_active(to) => {}
                (Some(to), ..) => {
                    let to = to.clone();
                    self.change_profiles(move |state| switch_to(state, &to));
                }
                (None, 0, _) => self.change_profiles(commands::create_profile),
                (None, 1, Some(of)) => {
                    self.change_profiles(move |state| commands::duplicate_profile(state, &of));
                }
                (None, 2, Some(from)) => {
                    self.profile_menu.rename_error = None;
                    self.profile_menu.asking = Some(Asking::Rename {
                        to: from.clone(),
                        from,
                    });
                }
                (None, 3, Some(name)) => self.profile_menu.asking = Some(Asking::Delete(name)),
                _ => {}
            }
        }
        let mut menu = std::mem::take(&mut self.profile_menu);
        let mut go = None;
        match &mut menu.asking {
            Some(Asking::Rename { from, to }) => {
                match rename_dialog(ui, to, menu.rename_error.as_deref(), menu.busy) {
                    Some(true) if to.trim() == from.as_str() => menu.asking = None,
                    Some(true) => go = Some((from.clone(), Some(to.trim().to_owned()))),
                    Some(false) => menu.asking = None,
                    None => {}
                }
            }
            Some(Asking::Delete(name)) => {
                let next = names
                    .iter()
                    .find(|n| !same_name(n, name))
                    .map_or("", String::as_str);
                let text = format!("\"{name}\" will be deleted. CaseControl switches to \"{next}\".");
                match w::confirm(ui, "Delete profile?", &[&text], "Delete", true, menu.busy) {
                    Some(true) => go = Some((name.clone(), None)),
                    Some(false) => menu.asking = None,
                    None => {}
                }
            }
            None => {}
        }
        self.profile_menu = menu;
        match go {
            Some((from, Some(to))) => self.rename_profile(from, to),
            Some((name, None)) => self.change_profiles(move |state| commands::delete_profile(state, &name)),
            None => {}
        }
    }

    fn rename_profile(&mut self, from: String, to: String) {
        self.profile_menu.busy = true;
        self.profile_menu.rename_error = None;
        self.core.job(
            "cc-profile",
            move |core| commands::rename_profile(&core.state, &from, &to),
            |app, done| {
                app.profile_menu.busy = false;
                match done {
                    Ok(()) => app.profile_menu.asking = None,
                    Err(err) => app.profile_menu.rename_error = Some(err),
                }
                app.read_profiles();
            },
        );
    }
}

/// Asks for a new name in `to`. Returns whether to take it.
fn rename_dialog(ui: &mut Ui, to: &mut String, error: Option<&str>, busy: bool) -> Option<bool> {
    let ready = !busy && !to.trim().is_empty();
    let mut enter = false;
    let look = FieldLook {
        name: "Profile name",
        placeholder: "Profile name",
        w: theme::DIALOG.min(ui.size().0 - 48.0) - 2.0 * 24.0 - 2.0 * ui.hair(1.0),
        font: MD,
        max: NAME_MAX,
        invalid: error.is_some(),
        disabled: false,
    };
    let body = |ui: &mut Ui| {
        let id = ui.id("Profile name");
        enter = ui.key(id, |k, _| k == Key::Enter).is_some();
        ui.text_field(id, to, look);
        if let Some(error) = error {
            w::notice(ui, Tone::Error, error, &[]);
        }
    };
    let (answer, dismissed) = w::dialog(ui, "Rename profile", Role::Dialog, busy, body, |ui| {
        let cancel = Button::new("Cancel").disabled(busy).show(ui);
        let rename = Button::new("Rename").primary().disabled(!ready).show(ui);
        (rename, cancel)
    });
    match answer {
        Some((true, _)) => Some(true),
        _ if enter && ready => Some(true),
        Some((_, true)) => Some(false),
        _ => dismissed.then_some(false),
    }
}
