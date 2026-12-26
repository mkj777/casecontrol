//! The sample programs a conflict scan finds. They exist only here: ending one or switching its autostart changes this
//! list and nothing on the PC.

use cc_conflicts::{
    ActionError, AutostartEntry, AutostartLocation, AutostartSource, Catalog, DynamicLighting, Hive,
    InstalledApp, OpenRgbPortProbe, PathSource, ProcessInfo, ProcessSource, RegistrySource, ScanError,
    Scanner, ServiceInfo, ServiceKind, ServiceSource, ServiceState, StartType, SystemOps, current_session_id,
};
use parking_lot::{Mutex, MutexGuard};

struct Pc {
    processes: Vec<ProcessInfo>,
    services: Vec<ServiceInfo>,
    autostart: Vec<AutostartEntry>,
}

static PC: Mutex<Option<Pc>> = Mutex::new(None);

fn pc() -> MutexGuard<'static, Option<Pc>> {
    let mut guard = PC.lock();
    guard.get_or_insert_with(sample);
    guard
}

fn sample() -> Pc {
    let process = |pid, name: &str, folder: &str| ProcessInfo {
        pid,
        name: name.to_owned(),
        exe_path: Some(format!(r"C:\Program Files\{folder}\{name}")),
        session_id: current_session_id(),
    };
    let service = |name: &str, kind, state, start_type| ServiceInfo {
        name: name.to_owned(),
        display_name: name.to_owned(),
        kind,
        state,
        start_type: Some(start_type),
        binary_path: Some(format!(r"C:\Program Files\{name}\{name}.exe")),
    };
    let run = |location, name: &str, folder: &str, exe: &str| AutostartEntry {
        location,
        name: name.to_owned(),
        command: format!(r#""C:\Program Files\{folder}\{exe}" --background"#),
        executable: Some(format!(r"C:\Program Files\{folder}\{exe}")),
        approved: None,
    };
    Pc {
        processes: vec![
            process(4100, "SignalRgb.exe", "SignalRgb"),
            process(4212, "lghub_agent.exe", "LGHUB"),
            process(4216, "lghub_system_tray.exe", "LGHUB"),
            process(5108, "MSIAfterburner.exe", "MSI Afterburner"),
            process(5520, "FanControl.exe", "FanControl"),
        ],
        services: vec![
            service(
                "SignalRgb.Service",
                ServiceKind::Win32,
                ServiceState::Stopped,
                StartType::Auto,
            ),
            service(
                "SignalRgbDriver",
                ServiceKind::Driver,
                ServiceState::Running,
                StartType::Manual,
            ),
            service(
                "OpenRGB",
                ServiceKind::Win32,
                ServiceState::Running,
                StartType::Auto,
            ),
            service(
                "LGHUBUpdaterService",
                ServiceKind::Win32,
                ServiceState::Running,
                StartType::Auto,
            ),
        ],
        autostart: vec![
            run(
                AutostartLocation::HkcuRun,
                "SignalRgb",
                "SignalRgb",
                "SignalRgb.exe",
            ),
            run(
                AutostartLocation::HklmRun,
                "LGHUB",
                "LGHUB",
                "lghub_system_tray.exe",
            ),
        ],
    }
}

struct DemoPc;

impl ProcessSource for DemoPc {
    fn processes(&self) -> Result<Vec<ProcessInfo>, ScanError> {
        Ok(pc().as_ref().map(|pc| pc.processes.clone()).unwrap_or_default())
    }
}

impl ServiceSource for DemoPc {
    fn services(&self) -> Result<Vec<ServiceInfo>, ScanError> {
        Ok(pc().as_ref().map(|pc| pc.services.clone()).unwrap_or_default())
    }
}

impl AutostartSource for DemoPc {
    fn autostart_entries(&self) -> Result<Vec<AutostartEntry>, ScanError> {
        Ok(pc().as_ref().map(|pc| pc.autostart.clone()).unwrap_or_default())
    }
}

impl RegistrySource for DemoPc {
    fn installed_apps(&self) -> Result<Vec<InstalledApp>, ScanError> {
        let app = |name: &str, version: &str| InstalledApp {
            display_name: name.to_owned(),
            version: Some(version.to_owned()),
            publisher: None,
            install_location: None,
            hive: Hive::HklmNative,
        };
        Ok(vec![
            app("SignalRgb", "2.5.1"),
            app("OpenRGB", "1.0"),
            app("Logitech G HUB", "2026.10"),
            app("CORSAIR iCUE 5 Software", "5.30"),
            app("MSI Afterburner 4.6.6", "4.6.6"),
            app("HWiNFO64", "8.30"),
        ])
    }

    fn dynamic_lighting(&self) -> Result<Option<DynamicLighting>, ScanError> {
        Ok(None)
    }
}

impl PathSource for DemoPc {
    fn existing(&self, _template: &str) -> Option<String> {
        None
    }
}

impl OpenRgbPortProbe for DemoPc {
    fn openrgb_listening(&self) -> bool {
        false
    }
}

/// A scanner that finds the sample programs instead of the PC's.
pub fn scanner() -> Scanner {
    Scanner::new(Catalog::embedded(), DemoPc, DemoPc, DemoPc)
        .with_autostart(DemoPc)
        .with_paths(DemoPc)
        .with_openrgb_probe(DemoPc)
}

/// Conflict actions on the sample programs.
#[derive(Debug, Clone, Copy, Default)]
pub struct DemoOps;

impl SystemOps for DemoOps {
    fn terminate_process(&self, pid: u32, _name: &str, _reason: &str) -> Result<(), ActionError> {
        if let Some(pc) = pc().as_mut() {
            pc.processes.retain(|p| p.pid != pid);
        }
        Ok(())
    }

    fn stop_service(&self, name: &str) -> Result<(), String> {
        change_service(name, |s| s.state = ServiceState::Stopped)
    }

    fn set_service_start_type(&self, name: &str, start_type: StartType) -> Result<(), String> {
        change_service(name, |s| s.start_type = Some(start_type))
    }

    fn set_startup_approved(
        &self,
        location: AutostartLocation,
        name: &str,
        enabled: bool,
    ) -> Result<(), String> {
        let mut guard = pc();
        let entry = guard
            .as_mut()
            .and_then(|pc| {
                pc.autostart
                    .iter_mut()
                    .find(|a| a.location == location && a.name == name)
            })
            .ok_or_else(|| format!("no autostart entry {name}"))?;
        entry.approved = Some(enabled);
        Ok(())
    }
}

fn change_service(name: &str, change: impl FnOnce(&mut ServiceInfo)) -> Result<(), String> {
    let mut guard = pc();
    let service = guard
        .as_mut()
        .and_then(|pc| pc.services.iter_mut().find(|s| s.name == name))
        .ok_or_else(|| format!("no service {name}"))?;
    change(service);
    Ok(())
}

#[cfg(test)]
mod tests {
    use cc_conflicts::ScanOptions;

    use super::*;

    #[test]
    fn a_stopped_sample_program_is_not_running_any_more() {
        let running = || {
            scanner()
                .scan(&ScanOptions::default())
                .findings
                .into_iter()
                .find(|f| f.entry_id == "openrgb")
                .map(|f| f.running)
        };
        assert_eq!(running(), Some(true));
        DemoOps.stop_service("OpenRGB").expect("the sample service");
        assert_eq!(running(), Some(false));
        assert!(
            DemoOps.stop_service("Spooler").is_err(),
            "nothing real is reachable"
        );
    }
}
