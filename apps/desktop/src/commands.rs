//! What the panel and the tray menu can do: everything that changes a device, a profile or a setting, with the checks
//! that keep hidden devices and zones dark and the saves that go with it.
//!
//! Errors are sentences for the user. What takes its time (a device's answer can take up to 3 s, a file, a scan) says
//! so and belongs in a job ([`crate::core::Core::job`]); the rest returns at once and is called from the window.

use std::collections::{BTreeMap, BTreeSet};

use cc_config::{HomeAssistant, Profile};
use cc_core::{DeviceId, Effect, ModeState, Rgb};
use cc_engine::{
    ApplyReport, DetectFailure, DeviceView, EngineHandle, LightingView, ReleaseReport, Snapshot,
    mask_hidden_zones,
};

use crate::conflict_actions::{
    ActionReport, check_catalogue_id, conflict_view, run_and_report, run_scan, scan_and_keep, set_dont_ask_in,
};
use crate::conflict_plan::{ResolveItem, plan_autostart, plan_resolve};
use crate::conflicts::ConflictScan;
use crate::hidden::{
    HiddenEntry, hidden_device_error, hidden_devices, hidden_view, hidden_zone_map, hidden_zones,
    is_device_hidden,
};
use crate::prefs::{SettingsPatch, SettingsView, apply_patch, record_zone_size};
use crate::profiles::{ProfileList, duplicate_name, last_after_rename, next_profile_name, plan_delete};
use crate::state::AppState;

/// What the panel shows of the devices.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceList {
    /// Controlled devices, sorted by kind, then name.
    pub devices: Vec<DeviceView>,
    /// Devices that were found but could not be brought up.
    pub failures: Vec<DetectFailure>,
    /// Why the engine is not running, if it is not.
    pub engine_error: Option<String>,
    /// What the user hid, by device id (also for devices that are not connected now).
    pub hidden: BTreeMap<DeviceId, HiddenEntry>,
    /// Master brightness (from the settings while the engine is not running).
    pub lighting: LightingView,
}

fn err_string(err: impl std::fmt::Display) -> String {
    err.to_string()
}

/// The devices as they are now. Returns at once.
pub fn device_list(state: &AppState) -> DeviceList {
    let (hidden, saved) = {
        let settings = state.settings();
        (
            hidden_view(&settings),
            LightingView {
                master_brightness: settings.master_brightness,
            },
        )
    };
    match state.engine() {
        Ok(engine) => DeviceList {
            devices: engine.devices(),
            failures: engine.failures(),
            engine_error: None,
            hidden,
            lighting: engine.lighting(),
        },
        Err(_) => DeviceList {
            devices: Vec::new(),
            failures: Vec::new(),
            engine_error: state.engine_error(),
            hidden,
            lighting: saved,
        },
    }
}

/// Fails if device `id` is hidden; otherwise returns the names of its hidden zones.
fn visible_device(state: &AppState, id: &DeviceId) -> Result<BTreeSet<String>, String> {
    let settings = state.settings();
    if is_device_hidden(&settings, id) {
        return Err(hidden_device_error(id));
    }
    Ok(hidden_zones(&settings, id))
}

/// The engine's view of device `id`, or an error for an unknown device.
fn describe(engine: &EngineHandle, id: &DeviceId) -> Result<DeviceView, String> {
    engine.device(id).ok_or_else(|| format!("unknown device {id}"))
}

/// Switches to profile `name` (ADR 0001 #40): saves a pending change of the active profile, applies `name` with its
/// device brightness (connected devices it has nothing for fall back to their own mode, else the fallback colour) and
/// makes it active. Waits for the devices.
pub fn apply_profile(state: &AppState, name: &str) -> Result<ApplyReport, String> {
    let lock = state.profile_lock();
    state.flush_profile_locked(&lock);
    state.switch_profile_locked(&lock, name)
}

/// Releases every device that is not faulted; the report counts the devices that were driven and are released now.
/// Waits for the devices.
pub fn release_all(state: &AppState) -> Result<ReleaseReport, String> {
    let report = state.engine()?.release_all();
    tracing::info!(
        released = report.released,
        failed = report.failed.len(),
        "release all"
    );
    Ok(report)
}

/// Shows one colour per LED in direct mode (coalesced to the frame rate by the engine). Refused for a hidden
/// device; hidden zones are sent black. Returns at once.
pub fn set_direct(state: &AppState, id: &DeviceId, mut colors: Vec<Rgb>) -> Result<(), String> {
    let engine = state.engine()?;
    let hidden = visible_device(state, id)?;
    if !hidden.is_empty() {
        mask_hidden_zones(&describe(engine, id)?.description, &hidden, &mut colors);
    }
    engine.set_direct(id, colors).map_err(err_string)?;
    state.profile_changed();
    Ok(())
}

/// Shows an effect CaseControl calculates itself (ADR 0001 #52). Refused for a device that is left alone. Returns at once.
pub fn set_effect(state: &AppState, id: &DeviceId, effect: Effect) -> Result<(), String> {
    let engine = state.engine()?;
    visible_device(state, id)?;
    engine.set_effect(id, effect).map_err(err_string)?;
    state.profile_changed();
    Ok(())
}

/// Switches a device to a hardware mode. Refused for a device that is left alone. Waits for the device.
pub fn set_mode(state: &AppState, id: &DeviceId, mode: ModeState) -> Result<(), String> {
    let engine = state.engine()?;
    visible_device(state, id)?;
    engine.set_mode(id, mode).map_err(err_string)?;
    state.profile_changed();
    Ok(())
}

/// Changes a resizable zone's LED count and remembers it by zone name in the settings. Waits for the device.
pub fn resize_zone(state: &AppState, id: &DeviceId, zone: usize, len: usize) -> Result<(), String> {
    let engine = state.engine()?;
    visible_device(state, id)?;
    let zone_name = describe(engine, id)?
        .description
        .zones
        .get(zone)
        .map(|z| z.name.clone())
        .ok_or_else(|| format!("no zone {zone}"))?;
    engine.resize_zone(id, zone, len).map_err(err_string)?;
    state
        .update_settings(|s| {
            record_zone_size(s, id, &zone_name, len);
            Ok(())
        })
        .map_err(|err| format!("The zone was resized, but the size could not be saved: {err}"))
}

/// Writes the device's current mode to its flash. Only on explicit user request. Waits for the device.
pub fn save_to_hardware(state: &AppState, id: &DeviceId) -> Result<(), String> {
    let engine = state.engine()?;
    visible_device(state, id)?;
    tracing::info!(%id, "saving to device flash on user request");
    engine.save_to_hardware(id).map_err(err_string)
}

/// Hands one device back to its hardware mode. Waits for the device.
pub fn release_device(state: &AppState, id: &DeviceId) -> Result<(), String> {
    state.engine()?.release(id).map_err(err_string)
}

/// Sets one device's brightness in percent (ADR 0001 #33). Refused for a hidden device. The value is saved to the
/// active profile (coalesced while a slider is dragged; ADR 0001 #40). Returns at once.
pub fn set_device_brightness(state: &AppState, id: &DeviceId, percent: u8) -> Result<(), String> {
    let engine = state.engine()?;
    visible_device(state, id)?;
    engine.set_device_brightness(id, percent).map_err(err_string)?;
    state.profile_changed();
    Ok(())
}

/// Sets the master brightness in percent, multiplied into every device (ADR 0001 #33). Devices it takes over are
/// saved to the active profile with what they show (ADR 0001 #40). Returns at once; [`save_master_brightness`] keeps
/// the final value.
pub fn set_master_brightness(state: &AppState, percent: u8) -> Result<(), String> {
    state
        .engine()?
        .set_master_brightness(percent.min(cc_config::FULL_BRIGHTNESS));
    state.profile_changed();
    Ok(())
}

/// Saves the master brightness in the settings (it is not part of a profile). Writes a file.
pub fn save_master_brightness(state: &AppState, percent: u8) -> Result<(), String> {
    state
        .update_settings(|s| {
            s.master_brightness = percent.min(cc_config::FULL_BRIGHTNESS);
            Ok(())
        })
        .map_err(|err| format!("The brightness was changed, but it could not be saved: {err}"))
}

/// Take over all, the counterpart of Release all: takes control of every released device that is neither hidden nor
/// faulted (its last setting, else the mode it shows on its own, else the default colour from the settings; ADR 0001
/// #36). What the devices show then is saved to the active profile (ADR 0001 #40). Returns at once.
pub fn take_over_all(state: &AppState) -> Result<(), String> {
    state.engine()?.connect_all();
    state.profile_changed();
    tracing::info!("take over all");
    Ok(())
}

/// Takes over one device as [`take_over_all`] does, at the brightness it had. Returns at once.
pub fn take_over(state: &AppState, id: &DeviceId) -> Result<(), String> {
    let brightness = describe(state.engine()?, id)?.brightness;
    set_device_brightness(state, id, brightness)
}

/// Takes changes back: the devices show again what they did when `to` was taken (ADR 0001 #50), and the active profile
/// forgets those that had never been set. Waits for the devices.
pub fn restore(state: &AppState, to: &Snapshot) -> Result<(), String> {
    let lock = state.profile_lock();
    let engine = state.engine()?;
    let master = to.master_brightness();
    let dimmed = engine.lighting().master_brightness != master;
    let report = engine.restore(to);
    state.profile_changed();
    let unset: Vec<_> = report.applied.iter().filter(|id| to.was_unset(id)).collect();
    if !unset.is_empty() {
        state.forget_in_profile_locked(&lock, &unset);
    }
    drop(lock);
    if dimmed {
        save_master_brightness(state, master)?;
    }
    all_applied(state, &report)
}

/// An error that names the devices of `report` that could not be set, if there are any.
pub fn all_applied(state: &AppState, report: &ApplyReport) -> Result<(), String> {
    if report.failed.is_empty() {
        return Ok(());
    }
    let name = |id| {
        let device = state.engine().ok().and_then(|e| e.device(id));
        device.map_or_else(|| id.to_string(), |d| d.description.info.name.clone())
    };
    let failed: Vec<_> = report
        .failed
        .iter()
        .map(|f| format!("{}: {}", name(&f.id), f.error))
        .collect();
    Err(format!("Some devices could not be set. {}", failed.join("; ")))
}

/// Sets the colour a takeover shows on a device with neither a setting nor a readback (ADR 0001 #36). Devices already
/// driven keep what they show. Returns at once; [`save_default_color`] keeps the final value.
pub fn set_default_color(state: &AppState, color: Rgb) {
    if let Ok(engine) = state.engine() {
        engine.set_default_color(color);
    }
}

/// Saves the takeover's default colour; if that fails the engine goes back to the saved one. Writes a file.
pub fn save_default_color(state: &AppState, color: Rgb) -> Result<(), String> {
    let saved = state.update_settings(|s| {
        s.default_color = color;
        Ok(())
    });
    let now = if saved.is_ok() {
        color
    } else {
        state.settings().default_color
    };
    set_default_color(state, now);
    saved
}

/// Hides or unhides a device (ADR 0001 #26) and saves that. Hiding releases the device to its own hardware mode;
/// unhiding changes nothing on the hardware. Either way the engine learns which devices brightness changes must
/// not take over. Waits for the device.
pub fn set_device_hidden(state: &AppState, id: &DeviceId, hidden: bool) -> Result<(), String> {
    state.update_settings(|s| {
        crate::hidden::set_device_hidden(s, id, hidden);
        Ok(())
    })?;
    tracing::info!(%id, hidden, "device visibility changed");
    if let Ok(engine) = state.engine() {
        engine.set_excluded(hidden_devices(&state.settings()));
        if hidden && engine.is_driven(id) {
            engine
                .release(id)
                .map_err(|err| format!("The device is hidden, but it could not be released: {err}"))?;
        }
    }
    Ok(())
}

/// Hides or unhides zone `zone_name` of a device (ADR 0001 #26) and saves that. The engine learns the hidden zones
/// first (as its dark zones) and keeps them black in every direct output from then on: if the device shows direct
/// colours, hiding a zone switches it off right away; unhiding leaves it off until the next colour change. Writes a
/// file.
pub fn set_zone_hidden(state: &AppState, id: &DeviceId, zone_name: &str, hidden: bool) -> Result<(), String> {
    let engine = state.engine()?;
    let view = describe(engine, id)?;
    if !view.description.zones.iter().any(|z| z.name == zone_name) {
        return Err(format!("{} has no zone {zone_name}", view.description.info.name));
    }
    // The engine gets the new zones while the settings are being changed, before the save, so a concurrent change of
    // another zone cannot hand it an older set; it re-masks a device it drives with direct colours itself.
    let saved = state.update_settings(|s| {
        crate::hidden::set_zone_hidden(s, id, zone_name, hidden);
        engine.set_dark_zones(hidden_zone_map(s));
        Ok(())
    });
    if let Err(err) = saved {
        // Not saved: the engine goes back to the zones that are still in the settings.
        engine.set_dark_zones(hidden_zone_map(&state.settings()));
        return Err(err);
    }
    tracing::info!(%id, zone = %zone_name, hidden, "zone visibility changed");
    Ok(())
}

/// Runs detection again; devices already under control are left alone. Takes as long as the devices do.
pub fn rescan(state: &AppState) {
    if let Ok(engine) = state.engine() {
        engine.rescan();
    }
}

/// Saves `profile` as a new profile and switches to it, under the profile lock.
fn create_and_switch(
    state: &AppState,
    make: impl FnOnce(&[String]) -> Result<Profile, String>,
) -> Result<(), String> {
    let lock = state.profile_lock();
    state.flush_profile_locked(&lock);
    let storage = state.storage()?;
    let names = storage.profiles.list().map_err(err_string)?;
    let profile = make(&names)?;
    storage.profiles.save(&profile).map_err(err_string)?;
    tracing::info!(profile = %profile.name, devices = profile.devices.len(), "profile created");
    state.switch_profile_locked(&lock, &profile.name).map(|_| ())
}

/// Creates an empty profile "Profile N" (lowest free N) and switches to it: connected devices fall back to their own
/// mode, else the fallback colour, at full device brightness (ADR 0001 #40). Waits for the devices.
pub fn create_profile(state: &AppState) -> Result<(), String> {
    create_and_switch(state, |names| {
        Ok(Profile {
            name: next_profile_name(names),
            devices: BTreeMap::new(),
            brightness: BTreeMap::new(),
        })
    })
}

/// Copies profile `name` as `"<name> copy"` (then `"<name> copy 2"`, ...) and switches to the copy (ADR 0001 #40).
/// Waits for the devices.
pub fn duplicate_profile(state: &AppState, name: &str) -> Result<(), String> {
    create_and_switch(state, |names| {
        let source = state.storage()?.profiles.load(name).map_err(err_string)?;
        Ok(Profile {
            name: duplicate_name(&source.name, names),
            ..source
        })
    })
}

/// Renames profile `from` to `to`; the active profile follows. Writes files.
pub fn rename_profile(state: &AppState, from: &str, to: &str) -> Result<(), String> {
    let lock = state.profile_lock();
    state.flush_profile_locked(&lock);
    state.storage()?.profiles.rename(from, to).map_err(err_string)?;
    let next = last_after_rename(state.settings().last_profile.as_deref(), from, to);
    match next {
        Some(next) => state.set_active_profile(&next),
        None => Ok(()),
    }
}

/// Deletes profile `name`. Refused for the last profile (there is always one, ADR 0001 #40). Deleting the active
/// profile switches to the first remaining one. Waits for the devices.
pub fn delete_profile(state: &AppState, name: &str) -> Result<(), String> {
    let lock = state.profile_lock();
    state.flush_profile_locked(&lock);
    let storage = state.storage()?;
    let names = storage.profiles.list().map_err(err_string)?;
    let active = state.settings().last_profile.clone();
    let next = plan_delete(&names, active.as_deref(), name).map_err(|refused| refused.to_string())?;
    storage.profiles.delete(name).map_err(err_string)?;
    tracing::info!(profile = %name.trim(), "profile deleted");
    match next {
        Some(next) => state.switch_profile_locked(&lock, &next).map(|_| ()),
        None => Ok(()),
    }
}

/// The profile names with the active one, or an empty list (logged) when they cannot be read.
pub fn profiles(state: &AppState) -> ProfileList {
    state.profile_list().unwrap_or_else(|err| {
        tracing::warn!(%err, "cannot list profiles");
        ProfileList::default()
    })
}

/// Closes programs, keeps them from starting with Windows, or both. What is to be closed is looked up anew; what needs
/// administrator rights (a service, a process this user may not end) runs in the elevated helper behind one UAC prompt.
/// Returns per-action results and the scan afterwards. Takes long.
pub fn resolve_conflicts(state: &AppState, items: &[ResolveItem]) -> ActionReport {
    let report = run_scan(state);
    let plan = plan_resolve(items, &report, cc_conflicts::current_session_id());
    tracing::info!(
        programs = items.len(),
        actions = plan.actions.len(),
        refused = plan.refused.len(),
        "closing programs on user request"
    );
    run_and_report(state, &report, &plan.actions, plan.refused)
}

/// Keeps a program from starting with Windows, or lets it start again. Works for every finding, vendor tools included.
/// Takes long.
pub fn set_autostart(state: &AppState, entry: &str, enabled: bool) -> Result<ActionReport, String> {
    let report = run_scan(state);
    let remembered = state.settings().conflicts.previous_start_types.clone();
    let actions = plan_autostart(entry, enabled, &report, &remembered)?;
    tracing::info!(entry = %entry, enabled, actions = actions.len(), "changing autostart on user request");
    Ok(run_and_report(state, &report, &actions, Vec::new()))
}

/// Clears or sets "Warn about it" for catalogue entry `entry`. Returns the view of the last scan with the new
/// setting. Writes a file, and scans if nothing was scanned yet.
pub fn set_dont_ask(state: &AppState, entry: &str, dont_ask: bool) -> Result<ConflictScan, String> {
    check_catalogue_id(entry)?;
    let changed = state.settings().conflicts.dont_ask.contains(entry) != dont_ask;
    if changed {
        state.update_settings(|s| {
            set_dont_ask_in(&mut s.conflicts.dont_ask, entry, dont_ask);
            Ok(())
        })?;
    }
    Ok(match state.last_scan() {
        Some(report) => conflict_view(state, &report),
        None => scan_and_keep(state),
    })
}

/// The settings as the panel shows them, with what is said under "Save colours to the devices".
pub fn settings_view(state: &AppState) -> SettingsView {
    SettingsView {
        save_to_devices_note: state.save_note(),
        ..SettingsView::of(&state.settings(), state.settings_error())
    }
}

/// Applies a partial settings change, saves it, and carries it over to the running app: frame rate and detector
/// switches go to the engine, autostart to the logon task (installed builds only, see [`crate::autostart`]). "Keep
/// colours when signing out" is read at exit. "Apply colours before sign-in" and "Save colours to the devices" have
/// their own functions ([`set_apply_before_sign_in`], [`AppState::set_save_to_devices`]), because they ask for a UAC
/// prompt or write to devices and must not keep other changes waiting meanwhile. Writes a file; switching a detector
/// on looks for its devices.
pub fn set_settings(state: &AppState, patch: &SettingsPatch) -> Result<(), String> {
    // The start-up autostart check must not act on a setting this patch changes meanwhile.
    let _autostart = patch.autostart.is_some().then(|| state.autostart_lock());
    let effects = state.update_settings(|s| {
        let effects = apply_patch(s, patch)?;
        if let Some(on) = effects.autostart {
            crate::autostart::apply(on)?;
        }
        Ok(effects)
    })?;
    if let Ok(engine) = state.engine() {
        if let Some(fps) = effects.frame_rate {
            engine.set_frame_rate(fps);
        }
        if effects.detectors_changed {
            engine.set_disabled_families(state.settings().disabled_families());
        }
        if effects.family_enabled {
            engine.rescan();
        }
    }
    Ok(())
}

/// Saves how to connect to Home Assistant (ADR 0001 #53). Writes a file.
pub fn set_home_assistant(state: &AppState, to: HomeAssistant) -> Result<(), String> {
    state.update_settings(|s| {
        s.home_assistant = to;
        Ok(())
    })
}

/// Shown when "Apply colours before sign-in" is switched in a build that is not installed.
pub const BOOT_TASK_DEBUG_REFUSAL: &str =
    "Apply colours before sign-in is only available in installed builds.";

/// "Apply colours before sign-in" (ADR 0001 #42): creates (`on`) or removes the start-up task through the elevated
/// helper (one UAC prompt, `RegisterBootTask` / `RemoveBootTask`). The setting changes only when the helper reports
/// success; a declined prompt or a failure leaves it as it was and returns the reason ([`boot_task_error_text`]:
/// the helper's complete sentences are shown as they are). When the outcome is unknown (the helper still ran at the
/// timeout) or the setting could not be saved, the task is read again and the switch follows what is there
/// ([`align_apply_before_sign_in`]). Refused in builds that are not installed (no task for a debug executable) and
/// while settings cannot be saved. Changes no other setting meanwhile, so lighting keeps working while the prompt is
/// open; holds the start-up task lock, so the start-up check does not run meanwhile. Waits for the user.
pub fn set_apply_before_sign_in(state: &AppState, on: bool) -> Result<(), String> {
    if !crate::autostart::manages_task() {
        tracing::info!(on, "not an installed build: start-up task not changed");
        return Err(BOOT_TASK_DEBUG_REFUSAL.to_owned());
    }
    if let Some(err) = state.settings_error() {
        return Err(err);
    }
    let _serial = state.boot_task_lock();
    let action = if on {
        cc_conflicts::Action::RegisterBootTask {}
    } else {
        cc_conflicts::Action::RemoveBootTask {}
    };
    tracing::info!(on, "apply colours before sign-in: asking the elevated helper");
    let planned = cc_conflicts::PlannedAction {
        entry_id: cc_conflicts::BOOT_TASK_ENTRY.to_owned(),
        action,
    };
    let outcomes = crate::world::run_as_admin(&[planned], cc_conflicts::current_session_id(), state.window());
    match outcomes.into_iter().next() {
        Some(outcome) if outcome.ok => {
            tracing::info!(on, "start-up task changed");
            if let Err(err) = state.update_settings(|s| {
                s.apply_before_sign_in = on;
                Ok(())
            }) {
                tracing::warn!(%err, "the start-up task changed, but the setting could not be saved");
                align_apply_before_sign_in(state, read_boot_task_state());
                return Err(format!(
                    "The start-up task was {}, but this could not be saved: {err}",
                    if on { "created" } else { "removed" }
                ));
            }
            Ok(())
        }
        Some(outcome) => {
            let reason = outcome
                .error
                .unwrap_or_else(|| "the elevated helper reported no reason".to_owned());
            tracing::warn!(on, %reason, unknown = outcome.unknown, "start-up task not changed");
            if outcome.unknown {
                align_apply_before_sign_in(state, read_boot_task_state());
            }
            Err(boot_task_error_text(on, &reason))
        }
        None => Err("The elevated helper returned no result.".to_owned()),
    }
}

/// The text the settings show when the start-up task was not changed: the elevated helper's refusals are
/// complete sentences meant to be shown as they are (a prompt approved with another account, a request owned by
/// Administrators, a task under our name that is not ours) and name no direction, so they fit switching on and off
/// alike; a short reason gets a lead that says what failed ("not created" / "not removed").
pub fn boot_task_error_text(on: bool, reason: &str) -> String {
    let reason = reason.trim();
    let sentence = reason.starts_with(|c: char| c.is_uppercase()) && reason.ends_with('.');
    if sentence {
        reason.to_owned()
    } else {
        format!(
            "The start-up task was not {}: {reason}",
            if on { "created" } else { "removed" }
        )
    }
}

/// Whether "Apply colours before sign-in" should be on, from a read of the start-up task: off when there is none or
/// it is not ours, on when it is ours (also when it differs or is disabled; turning the switch off removes it).
/// `None` when the task could not be read (it may need administrator rights); the setting stays then.
pub fn boot_flag_from(read: &Result<cc_system::TaskState, String>) -> Option<bool> {
    use cc_system::TaskState;
    match read {
        Ok(TaskState::Missing | TaskState::Foreign(_)) => Some(false),
        Ok(TaskState::Matches | TaskState::Differs(_) | TaskState::Disabled) => Some(true),
        Err(_) => None,
    }
}

/// Reads the start-up task of the current user for this executable.
pub fn read_boot_task_state() -> Result<cc_system::TaskState, String> {
    let sid = crate::world::account()?;
    let exe = std::env::current_exe().map_err(err_string)?;
    let spec = cc_system::TaskSpec::boot(&sid, &exe).map_err(err_string)?;
    cc_system::task_state(crate::world::tasks().as_ref(), &spec).map_err(err_string)
}

/// Sets "Apply colours before sign-in" from `read` (see [`boot_flag_from`]) when it differs, logged. The caller holds
/// the start-up task lock. When the setting cannot be saved it still changes for this session, so Settings shows
/// what is there.
pub fn align_apply_before_sign_in(state: &AppState, read: Result<cc_system::TaskState, String>) {
    let Some(exists) = boot_flag_from(&read) else {
        if let Err(err) = read {
            tracing::info!(%err, "cannot read the start-up task; apply colours before sign-in left as it is");
        }
        return;
    };
    if state.settings().apply_before_sign_in == exists {
        return;
    }
    tracing::info!(task = ?read, setting = exists, "apply colours before sign-in follows the start-up task");
    let saved = state.update_settings(|s| {
        s.apply_before_sign_in = exists;
        Ok(())
    });
    if let Err(err) = saved {
        tracing::warn!(%err, "cannot save apply colours before sign-in; changed for this session only");
        state.change_unsaved(|s| s.apply_before_sign_in = exists);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_sentences_are_shown_as_given() {
        let other =
            cc_conflicts::boot_task::other_account_message("S-1-5-21-1-2-3-500", "S-1-5-21-1-2-3-1001");
        let admin = cc_conflicts::boot_task::ADMIN_OWNED_REQUEST_MESSAGE;
        // The helper refuses both directions with the same sentences: switching on and switching off show them as
        // they are, and they never name the wrong action ("set up" when removing, "removed" when creating).
        for on in [true, false] {
            for sentence in [other.as_str(), admin] {
                let text = boot_task_error_text(on, sentence);
                assert_eq!(text, sentence, "on = {on}");
                for wrong in ["not set up", "not created", "not removed"] {
                    assert!(!text.contains(wrong), "on = {on}: {text}");
                }
            }
        }
        let not_ours =
            cc_system::not_ours_message("CaseControl Start-up S-1-5-21-1-2-3-1001", "it runs as x");
        assert_eq!(boot_task_error_text(false, &not_ours), not_ours);
        // A short reason gets a lead.
        assert_eq!(
            boot_task_error_text(true, "the Windows permission prompt was declined"),
            "The start-up task was not created: the Windows permission prompt was declined"
        );
        assert_eq!(
            boot_task_error_text(false, "access denied"),
            "The start-up task was not removed: access denied"
        );
    }

    #[test]
    fn apply_before_sign_in_follows_the_start_up_task() {
        use cc_system::TaskState;
        assert_eq!(boot_flag_from(&Ok(TaskState::Missing)), Some(false));
        assert_eq!(boot_flag_from(&Ok(TaskState::Foreign("x".into()))), Some(false));
        assert_eq!(boot_flag_from(&Ok(TaskState::Matches)), Some(true));
        assert_eq!(
            boot_flag_from(&Ok(TaskState::Differs(vec!["path".into()]))),
            Some(true)
        );
        assert_eq!(boot_flag_from(&Ok(TaskState::Disabled)), Some(true));
        assert_eq!(
            boot_flag_from(&Err("access denied".into())),
            None,
            "unreadable: left as it is"
        );
    }
}
