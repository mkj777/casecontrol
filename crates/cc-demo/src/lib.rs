//! Sample devices, profiles and programs, to try and photograph CaseControl without touching a real device, setting,
//! process or service.
//!
//! The desktop app is built with this crate only by its `demo` cargo feature, which is never part of a release. Such a
//! build keeps all its files in [`dir`], finds the devices of [`backends`], scans the programs of [`scanner`] and runs
//! conflict actions through [`DemoOps`], which only change the sample programs in memory.

mod devices;
mod programs;
mod seed;

pub use devices::backends;
pub use programs::{DemoOps, scanner};
pub use seed::seed;

/// The environment variable that names the folder of the sample world.
pub const ENV: &str = "CASECONTROL_DEMO";

/// The folder of the sample world: the one [`ENV`] names, else one of its own among the temporary files.
pub fn dir() -> std::path::PathBuf {
    match std::env::var_os(ENV) {
        Some(dir) if !dir.is_empty() => dir.into(),
        _ => std::env::temp_dir().join("casecontrol-demo"),
    }
}
