//! Sample devices, profiles and programs, to try and photograph CaseControl without touching a real device, setting,
//! process or service.
//!
//! The desktop app is built with this crate only by its `demo` cargo feature, which is never part of a release. With
//! the feature on and [`ENV`] set to a folder, the app keeps all its files in that folder, finds the devices of
//! [`backends`], scans the programs of [`scanner`] and runs conflict actions through [`DemoOps`], which only change the
//! sample programs in memory.

mod devices;
mod programs;
mod seed;

pub use devices::backends;
pub use programs::{DemoOps, scanner};
pub use seed::seed;

/// The environment variable that names the demo's folder.
pub const ENV: &str = "CASECONTROL_DEMO";

/// The demo's folder, when the demo is switched on.
pub fn dir() -> Option<std::path::PathBuf> {
    std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
}
