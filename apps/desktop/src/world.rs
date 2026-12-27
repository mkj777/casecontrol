//! What CaseControl finds outside itself: its folders, the user's account, the devices, the tasks and the other
//! programs.
//!
//! In a build with the cargo feature `demo` all of it is the sample world of `cc-demo`, and nothing real is read or
//! changed: no device, no task, no process, no setting of the user, no update. `CASECONTROL_DEMO` names its folder.
//! Tests always run in it.
//!
//! The rest of the app reaches the real things only through here, in every way it can be started; a test at the end of
//! this file refuses the direct way. Only the elevated helper works on the real system by itself. The sample world never
//! starts it, and it refuses to run there.

use std::path::PathBuf;

use cc_config::Paths;
use cc_conflicts::{
    ActionOutcome, AutostartEntry, AutostartSource as _, PlannedAction, ScanOptions, ScanReport, SystemOps,
};
use cc_core::Backend;
use cc_system::TaskStore;

/// The id of the app: it names the running instance and the shortcuts' taskbar group. Releases up to 0.1.4 used it as
/// Tauri's identifier.
pub const APP_ID: &str = "de.maximiliankielholz.casecontrol";

/// Whether this is the sample world.
pub fn is_demo() -> bool {
    demo_dir().is_some()
}

fn demo_dir() -> Option<PathBuf> {
    #[cfg(test)]
    return Some(tests::dir());
    #[cfg(all(feature = "demo", not(test)))]
    return Some(cc_demo::dir());
    #[cfg(not(any(feature = "demo", test)))]
    None
}

/// The id under which this app allows one instance.
pub fn instance_id() -> String {
    if is_demo() {
        format!("{APP_ID}.demo")
    } else {
        APP_ID.to_owned()
    }
}

/// Where settings, profiles and logs live. `None` when the user's folders cannot be determined.
pub fn paths() -> Option<Paths> {
    match demo_dir() {
        Some(dir) => Some(Paths::at(&dir)),
        None => Paths::from_env(),
    }
}

/// The SID of the account CaseControl works for. It names the tasks and the lock that keeps two instances off the
/// devices. Every sample world has one of its own that no real account has, and with it its own lock and tasks.
pub fn account() -> Result<String, String> {
    if let Some(dir) = demo_dir() {
        use std::hash::{Hash as _, Hasher as _};
        let mut hasher = std::hash::DefaultHasher::new();
        dir.hash(&mut hasher);
        return Ok(format!("S-1-5-21-0-0-{}-1000", hasher.finish() as u32));
    }
    cc_system::current_user_sid().map_err(|e| format!("cannot determine the user: {e}"))
}

/// Fills an empty sample world. Does nothing in the real one.
pub fn prepare(paths: &Paths) {
    #[cfg(any(test, feature = "demo"))]
    if is_demo()
        && let Err(err) = cc_demo::seed(paths)
    {
        tracing::warn!(%err, "cannot write the sample profiles");
    }
    let _ = paths;
}

/// The drivers that look for devices.
pub fn backends() -> Vec<Box<dyn Backend>> {
    #[cfg(any(test, feature = "demo"))]
    if is_demo() {
        return cc_demo::backends();
    }
    cc_drivers::all_backends()
}

/// Looks for programs that compete for the devices. Takes a while; not for the window's thread.
pub fn scan(opts: &ScanOptions) -> ScanReport {
    #[cfg(any(test, feature = "demo"))]
    if is_demo() {
        return cc_demo::scanner().scan(opts);
    }
    cc_conflicts::Scanner::windows().scan(opts)
}

/// What closes programs and changes their autostart with the rights this process has.
pub fn ops() -> &'static dyn SystemOps {
    #[cfg(any(test, feature = "demo"))]
    if is_demo() {
        return &cc_demo::DemoOps;
    }
    &cc_conflicts::WindowsOps
}

/// The Task Scheduler. The sample world's has no task and keeps none.
pub fn tasks() -> Box<dyn TaskStore> {
    if is_demo() {
        return Box::new(cc_system::MemoryTaskStore::new());
    }
    Box::new(cc_system::WindowsTaskStore)
}

/// What starts with Windows on its own.
pub fn autostart_entries() -> Vec<AutostartEntry> {
    if is_demo() {
        return Vec::new();
    }
    cc_conflicts::WindowsAutostart
        .autostart_entries()
        .unwrap_or_else(|err| {
            tracing::warn!(%err, "cannot read autostart entries");
            Vec::new()
        })
}

/// Removes the user's `Run` entry `name`, which is CaseControl's own from an earlier version. Returns whether there
/// was one.
pub fn remove_run_entry(name: &str) -> Result<bool, String> {
    if is_demo() {
        return Ok(false);
    }
    cc_conflicts::remove_own_run_entry(name)
}

/// Puts CaseControl's icon on the taskbar instead of behind the arrow, unless the user has chosen a place for it. Can
/// take a few seconds; not for the window's thread.
pub fn show_icon() {
    if is_demo() {
        return;
    }
    match cc_system::taskbar::show_own_icon() {
        Ok(true) => tracing::info!("the icon is on the taskbar now"),
        Ok(false) => {}
        Err(err) => tracing::warn!(%err, "the icon cannot be put on the taskbar"),
    }
}

/// Runs `actions` with administrator rights, behind one Windows permission prompt that `owner` brings to the front.
pub fn run_as_admin(
    actions: &[PlannedAction],
    session: Option<u32>,
    owner: Option<isize>,
) -> Vec<ActionOutcome> {
    #[cfg(any(test, feature = "demo"))]
    if is_demo() {
        return cc_conflicts::execute(actions, &cc_demo::DemoOps);
    }
    crate::elevated::run_admin_batch(actions, session, owner)
}

#[cfg(test)]
mod tests {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use std::path::Path;
    use std::sync::OnceLock;

    use super::*;

    /// The sample world of this test: a folder in the build folder, empty at first. A test has the same one in every
    /// run, so nothing piles up. Its name is short because Windows does not take long paths everywhere.
    pub fn dir() -> PathBuf {
        static DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = DIR.get_or_init(|| {
            let mut test = DefaultHasher::new();
            std::thread::current().name().hash(&mut test);
            // target/debug/deps/<test program>
            let program = std::env::current_exe().expect("the test program");
            let target = program.ancestors().nth(3).expect("the build folder");
            let dir = target
                .join("tmp")
                .join(format!("world-{:08x}", test.finish() as u32));
            let _ = std::fs::remove_dir_all(&dir);
            dir
        });
        dir.clone()
    }

    /// What would reach the real folders, account, devices, tasks and programs without asking which world this is.
    const DIRECT: [&str; 11] = [
        "Paths::from_env",
        "current_user_sid",
        "all_backends",
        "WindowsTaskStore",
        "WindowsAutostart",
        "WindowsOps",
        "Scanner::windows",
        "remove_own_run_entry",
        "show_own_icon",
        "run_admin_batch",
        "run_elevated_helper",
    ];

    fn check(dir: &Path, seen: &mut usize) {
        for entry in std::fs::read_dir(dir).expect("the sources") {
            let path = entry.expect("the sources").path();
            if path.is_dir() {
                check(&path, seen);
            } else if !path.ends_with("src/world.rs") && !path.ends_with("src/elevated.rs") {
                let text = std::fs::read_to_string(&path).expect("a source file");
                for name in DIRECT {
                    assert!(
                        !text.contains(name),
                        "{} has {name}: go through `world`",
                        path.display()
                    );
                }
                *seen += 1;
            }
        }
    }

    /// An uninstaller that was tried with the sample world once deleted the real task of the installed app, because
    /// its clean-up did not come through here.
    #[test]
    fn the_app_reaches_the_real_system_only_through_this_module() {
        let mut seen = 0;
        check(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut seen);
        assert!(seen > 20, "only {seen} files looked at");
    }

    #[test]
    fn the_sample_world_has_its_own_account_and_no_tasks() {
        let sid = account().expect("an account");
        assert!(cc_system::is_user_sid(&sid), "{sid}");
        assert_ne!(Some(sid.clone()), cc_system::current_user_sid().ok());
        assert_eq!(account(), Ok(sid.clone()), "it stays the same");
        let spec =
            cc_system::TaskSpec::logon(&sid, Path::new(r"C:\x\casecontrol-desktop.exe")).expect("a task");
        assert!(tasks().read(&spec.name()).expect("readable").is_none());
        assert!(autostart_entries().is_empty());
        assert_eq!(remove_run_entry("CaseControl"), Ok(false));
    }
}
