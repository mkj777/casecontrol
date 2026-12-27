//! CaseControl, a native Windows app: one process, an icon in the notification area and a panel next to the clock,
//! drawn by `cc-ui` ([`ui`], ADR 0001 #49, #50).
//!
//! [`run`] shows the panel first and then looks for the devices beside it ([`core`]). Closing the panel frees
//! everything it needed; the colours stay, and the process does nothing until something happens. Every device is
//! let go exactly once at the end ([`core::Core::stop`]), whatever ends the app: Quit in the tray menu, a second
//! instance started with `--quit`, Update now, the uninstaller, sign-out and shutdown. That writes a pending profile
//! change, saves the colours to the devices when that switch is on, and releases the devices or keeps the colours on
//! them depending on why the app closes ([`power`], ADR 0001 #42). A `--quit` process itself never opens a device.
//!
//! There is always exactly one active profile, created as "Profile 1" when none exists; every change to what a device
//! shows is saved into it ([`autosave`], ADR 0001 #40). Devices the user wants left alone are not controlled, and zones
//! that are switched off stay dark ([`hidden`], ADR 0001 #26, #50).
//!
//! `main` handles four other modes before [`run`]: one HTTPS request ([`fetch`]), the [`elevated`] helper, the start-up
//! task's headless `--apply-at-boot` ([`boot`]) and the uninstaller's `--uninstall-cleanup` ([`cleanup`]). A command
//! line that names one of the latter two in any other than its exact form ends at once with an error code
//! ([`boot::malformed_mode_invocation`]), and the panel never starts in session 0 ([`refuse_session_zero`]).
//!
//! After the devices were found, a job looks for programs that compete for them; if a lighting suite does, the panel
//! opens with them once, also after a hidden start (ADR 0001 #31, #50, see [`conflicts`]). Closing them or keeping them
//! from starting with Windows happens only on the user's click ([`conflict_plan`], [`conflict_actions`]); what needs
//! administrator rights runs in the [`elevated`] helper mode of this same executable.
//!
//! Release builds update themselves from GitHub releases ([`updater`], ADR 0001 #39, #41), the app's only network
//! access. It has no telemetry, changes other software's autostart only reversibly and only on a click, and creates its
//! own logon and start-up tasks only when the user switches them on in Settings.

#[cfg(not(windows))]
compile_error!("CaseControl runs on Windows only");

pub mod autosave;
pub mod autostart;
pub mod boot;
pub mod cleanup;
pub mod commands;
pub mod conflict_actions;
pub mod conflict_plan;
pub mod conflicts;
pub mod core;
pub mod elevated;
pub mod fetch;
pub mod hidden;
pub mod house;
pub mod logging;
pub mod power;
pub mod prefs;
pub mod profiles;
pub mod state;
pub mod ui;
pub mod updater;
pub mod world;

use std::ffi::OsStr;
use std::sync::Arc;

use cc_system::instance::{self, Instance, Listener};
use cc_ui::window;

use crate::core::{Core, Exit, Link};
use crate::state::AppState;
use crate::updater::{InstallOutcome, Restart};

/// Command-line flag that starts the app with the window hidden (used by autostart).
pub const HIDDEN_FLAG: &str = "--hidden";

/// Command-line flag that asks a running instance to shut down (releasing every device) and starts nothing itself.
pub const QUIT_FLAG: &str = "--quit";

/// Command-line flag the uninstaller's clean-up uses to stop a running instance: it releases every device, never saves
/// to them and never installs a pending update; starts nothing itself.
pub const UNINSTALL_QUIT_FLAG: &str = "--quit-for-uninstall";

/// What a command line asks the desktop app to do. `--elevated-actions` is not parsed here: `main` handles it
/// before anything else (see [`elevated::helper_main`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LaunchArgs {
    /// `--hidden`: start with the window hidden.
    pub hidden: bool,
    /// `--quit`: make the running instance shut down; never start one.
    pub quit: bool,
    /// `--quit-for-uninstall`: make the running instance shut down for the uninstaller; never start one.
    pub uninstall_quit: bool,
}

impl LaunchArgs {
    /// Whether this process only asks a running instance to quit (either flag) and never starts one.
    pub fn quits(&self) -> bool {
        self.quit || self.uninstall_quit
    }

    /// Parses a command line including the program name, which is skipped. Flags match exactly; unknown
    /// arguments are ignored. Takes OS strings so a non-Unicode argument is simply not a flag instead of a panic.
    pub fn parse<I, S>(args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut parsed = Self::default();
        for arg in args.into_iter().skip(1) {
            let arg = arg.as_ref();
            if arg == OsStr::new(HIDDEN_FLAG) {
                parsed.hidden = true;
            } else if arg == OsStr::new(QUIT_FLAG) {
                parsed.quit = true;
            } else if arg == OsStr::new(UNINSTALL_QUIT_FLAG) {
                parsed.uninstall_quit = true;
            }
        }
        parsed
    }
}

/// The window never starts in session 0 (services, the start-up task's S4U logon): returns the exit code when the
/// process runs there (logged), `None` otherwise or when the session cannot be read.
pub fn refuse_session_zero() -> Option<i32> {
    match cc_system::current_session_id() {
        Ok(0) => {
            logging::init();
            tracing::error!("CaseControl's window cannot start in session 0; exiting");
            Some(boot::EXIT_BAD_INVOCATION)
        }
        _ => None,
    }
}

/// The arguments CaseControl restarts with after Update now: the current command line without the program name,
/// `--hidden`, `--quit` and `--quit-for-uninstall`. The user clicked Update now in the window, so the new version must show it even when
/// this instance was started hidden by autostart.
pub fn update_now_args<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter()
        .skip(1)
        .filter(|a| {
            let a = a.as_ref();
            a != OsStr::new(HIDDEN_FLAG) && a != OsStr::new(QUIT_FLAG) && a != OsStr::new(UNINSTALL_QUIT_FLAG)
        })
        .map(|a| a.as_ref().to_string_lossy().into_owned())
        .collect()
}

/// The panel (ADR 0001 #50): as wide as its controls need, as high as what it shows. Updates are looked for at the
/// given pace.
const WINDOW: window::Options = window::Options {
    title: "CaseControl",
    class: "CaseControl",
    width: 372.0,
    most: 880.0,
    icon: 1,
    icon_added: world::show_icon,
    every: updater::CHECK_INTERVAL,
};

/// Runs the app and returns the process's exit code.
///
/// With another instance running, this one only hands its command line over (which shows that instance's window, or
/// ends it with `--quit`) and returns.
pub fn run() -> i32 {
    logging::init();
    let launch = LaunchArgs::parse(std::env::args_os());
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        hidden = launch.hidden,
        quit = launch.quit,
        uninstall_quit = launch.uninstall_quit,
        "CaseControl starting"
    );
    let id = world::instance_id();
    let instance = match instance::claim(&id) {
        Ok(Some(instance)) => Some(instance),
        Ok(None) => {
            let args: Vec<String> = std::env::args_os()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let heard = instance::hand_over(&id, &args);
            tracing::info!(heard, "another instance is running; handed over to it");
            return 0;
        }
        Err(err) => {
            tracing::error!(%err, "cannot tell whether another instance is running");
            None
        }
    };
    if launch.quits() {
        tracing::info!("asked to quit: no running instance; exiting");
        return 0;
    }

    let link = Link::default();
    let to_window = link.clone();
    let updater = updater::create(move |view| {
        let view = view.clone();
        to_window.tell(move |app| app.update_changed(view));
    });
    // A pending update is installed before any device is opened; the installer starts the new version with the same
    // arguments. Otherwise (nothing pending, not an installed build) go on.
    let args = std::env::args_os().skip(1);
    let args = args.map(|a| a.to_string_lossy().into_owned()).collect();
    if let InstallOutcome::Installing(_) = updater.install_pending(&Restart::With(args)) {
        return 0;
    }

    let core = Core::new(AppState::load(), updater, link);
    // The devices are looked for while the window is being made.
    core.start(ui::App::devices_found);
    let mut listener = None;
    let shown = {
        let (core, instance, listener) = (core.clone(), &instance, &mut listener);
        window::run(WINDOW, move |waker, win| {
            core.state.set_window(waker.hwnd());
            core.link().connect(waker);
            *listener = instance.as_ref().and_then(|i| listen(i, &core));
            if !launch.hidden && !core.state.settings().start_minimized {
                win.show();
            }
            ui::App::new(core)
        })
    };
    if let Err(err) = shown {
        tracing::error!(%err, "the window cannot be created");
        window::error_box(
            "CaseControl",
            &format!("CaseControl cannot open its window: {err}"),
        );
        core.stop(false);
        return 1;
    }
    // The window and the icon are gone; the devices may take a moment longer.
    core.stop(false);
    drop(listener);
    match core.exit() {
        Exit::Quit => {
            core.updater.install_pending(&Restart::No);
        }
        Exit::Update => {
            let args = update_now_args(std::env::args_os());
            let outcome = core.updater.install_pending(&Restart::With(args.clone()));
            if !matches!(outcome, InstallOutcome::Installing(_)) {
                tracing::error!(
                    ?outcome,
                    "update now: nothing was installed; starting CaseControl again"
                );
                drop(instance);
                start_again(&args);
            }
        }
        Exit::Leave => {}
    }
    tracing::info!("CaseControl ended");
    0
}

/// Does what later instances ask for. A quit lets go of the devices before the other instance hears back, because it
/// (and the uninstaller behind it) relies on that.
fn listen(instance: &Instance, core: &Arc<Core>) -> Option<Listener> {
    let core = core.clone();
    let heard = move |args: Vec<String>| {
        let asked = LaunchArgs::parse(&args);
        tracing::info!(?args, "another instance was started");
        if asked.quits() {
            core.set_exit(if asked.uninstall_quit {
                Exit::Leave
            } else {
                Exit::Quit
            });
            core.stop(asked.uninstall_quit);
            core.link().tell(ui::App::quit);
        } else {
            core.link().tell(ui::App::show);
        }
    };
    instance
        .listen(heard)
        .map_err(|err| tracing::error!(%err, "cannot hear later instances"))
        .ok()
}

/// Starts a new CaseControl process with `args`. The caller has given up being the running instance, so the new one
/// does not hand its arguments back.
fn start_again(args: &[String]) {
    let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(args).spawn());
    if let Err(err) = started {
        tracing::error!(%err, "cannot start CaseControl again");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> LaunchArgs {
        LaunchArgs::parse(args)
    }

    #[test]
    fn hidden_flag_is_detected_after_program_name() {
        assert!(parse(&["casecontrol.exe", "--hidden"]).hidden);
        assert!(parse(&["casecontrol.exe", "--other", "--hidden"]).hidden);
        assert!(!parse(&["casecontrol.exe"]).hidden);
        assert!(!parse(&["--hidden"]).hidden);
        assert!(!parse(&["casecontrol.exe", "--hidden=false"]).hidden);
    }

    #[test]
    fn quit_flag_is_detected_after_program_name() {
        assert_eq!(
            parse(&["casecontrol.exe", "--quit"]),
            LaunchArgs {
                hidden: false,
                quit: true,
                uninstall_quit: false
            }
        );
        assert_eq!(
            parse(&["casecontrol.exe", "--hidden", "--quit"]),
            LaunchArgs {
                hidden: true,
                quit: true,
                uninstall_quit: false
            }
        );
        assert!(!parse(&["--quit"]).quit);
        assert!(!parse(&["casecontrol.exe"]).quit);
        assert!(!parse(&["casecontrol.exe", "--quit=true"]).quit);
        assert!(!parse(&["casecontrol.exe", "--QUIT"]).quit);
        assert!(!parse(&["casecontrol.exe", "quit"]).quit);
        assert_eq!(parse(&[]), LaunchArgs::default());
    }

    #[test]
    fn uninstall_quit_flag_is_its_own() {
        let parsed = parse(&["casecontrol.exe", "--quit-for-uninstall"]);
        assert!(parsed.uninstall_quit && !parsed.quit && parsed.quits());
        assert!(!parse(&["casecontrol.exe", "--quit"]).uninstall_quit);
        assert!(parse(&["casecontrol.exe", "--quit"]).quits());
        assert!(!parse(&["casecontrol.exe", "--hidden"]).quits());
        assert!(!parse(&["--quit-for-uninstall"]).uninstall_quit);
        assert_eq!(
            update_now_args(["casecontrol.exe", "--quit-for-uninstall", "--other"]),
            vec!["--other".to_owned()]
        );
    }

    #[test]
    fn update_now_restarts_without_hidden_or_quit() {
        assert_eq!(
            update_now_args([r"C:\Apps\casecontrol.exe", "--hidden"]),
            Vec::<String>::new()
        );
        assert_eq!(
            update_now_args(["casecontrol.exe", "--hidden", "--other", "--quit", "two words"]),
            vec!["--other".to_owned(), "two words".to_owned()]
        );
        // Exact matches only, like `LaunchArgs::parse`; the program name is never passed on.
        assert_eq!(
            update_now_args(["casecontrol.exe", "--hidden=false", "--HIDDEN"]),
            vec!["--hidden=false".to_owned(), "--HIDDEN".to_owned()]
        );
        assert!(update_now_args(Vec::<String>::new()).is_empty());
    }

    #[test]
    fn forwarded_second_instance_args_parse() {
        let args = vec![r"C:\Apps\casecontrol.exe".to_owned(), "--quit".to_owned()];
        assert!(LaunchArgs::parse(&args).quit);
    }

    #[test]
    fn non_unicode_argument_does_not_panic() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;

        let lone_surrogate = OsString::from_wide(&[0xD800]);
        assert_eq!(
            LaunchArgs::parse([OsString::from("casecontrol.exe"), lone_surrogate.clone()]),
            LaunchArgs::default()
        );
        let parsed = LaunchArgs::parse([
            OsString::from("casecontrol.exe"),
            lone_surrogate,
            OsString::from("--hidden"),
            OsString::from("--quit"),
        ]);
        assert!(parsed.hidden && parsed.quit);
    }
}
