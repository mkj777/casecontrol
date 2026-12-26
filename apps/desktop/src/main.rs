// Prevents an additional console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env::args_os;
use std::process::exit;

use casecontrol_desktop_lib as app;

fn main() {
    // One HTTPS request for the running instance (`--fetch`).
    if let Some(code) = app::fetch::fetch_main(args_os()) {
        exit(code);
    }
    // Elevated helper mode (`--elevated-actions <file>`): runs before the single-instance guard or the engine.
    if let Some(code) = app::elevated::helper_main(args_os()) {
        exit(code);
    }
    // A command line that names a headless mode in another than its exact form starts nothing (fail closed).
    if let Some(code) = app::boot::mode_guard_main(args_os()) {
        exit(code);
    }
    // The start-up task (`--apply-at-boot`, ADR 0001 #42): applies the colours headless and exits.
    if let Some(code) = app::boot::boot_main(args_os()) {
        exit(code);
    }
    // The uninstaller's clean-up (`--uninstall-cleanup`): tasks and saved device state.
    if let Some(code) = app::cleanup::cleanup_main(args_os()) {
        exit(code);
    }
    // The window never starts in session 0.
    if let Some(code) = app::refuse_session_zero() {
        exit(code);
    }
    exit(app::run());
}
