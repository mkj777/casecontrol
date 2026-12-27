//! What a scan for other programs found, as the panel shows it. Actions are checked against a fresh scan in
//! `conflict_actions` (so a list that is out of date cannot end a process that took over a pid).

use cc_config::ConflictSettings;
use cc_conflicts::{AFFECTS_ALL, Class, Finding, ScanReport, Severity, autostart_actions};
use cc_core::DeviceId;
use cc_engine::DeviceView;

use crate::conflict_plan::{CloseTarget, close_targets, remembered_start_type};

/// One of our devices a finding may interfere with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AffectedDevice {
    /// Device id.
    pub id: DeviceId,
    /// Display name.
    pub name: String,
}

/// A finding plus the devices under our control it affects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindingView {
    /// The finding as `cc-conflicts` reports it.
    pub finding: Finding,
    /// Detected devices whose family the finding lists in `affects` (all of them for `"all"`).
    pub affected_devices: Vec<AffectedDevice>,
    /// The user switched off "Warn about it".
    pub dont_ask: bool,
    /// What "Close" ends: its processes in this session and its running Win32 services.
    pub close_targets: Vec<CloseTarget>,
    /// At least one of its autostart items is on and can be turned off.
    pub autostart_on: bool,
    /// At least one autostart item is off and can be turned back on: a switched-off Run / Startup folder entry, or a
    /// service CaseControl set to Manual.
    pub can_reenable: bool,
}

impl FindingView {
    /// It runs, writes to the same kinds of devices, and can be closed. A driver that is still loaded without its
    /// program does nothing on its own, and nothing could be done about it.
    pub fn interferes(&self) -> bool {
        let f = &self.finding;
        let writes = f.severity == Severity::High || f.class == Class::Suite;
        f.running && writes && !self.close_targets.is_empty()
    }

    /// A lighting suite that will interfere again: it starts with Windows.
    pub fn comes_back(&self) -> bool {
        self.finding.class == Class::Suite && self.autostart_on
    }
}

/// Result of a conflict scan for the panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConflictScan {
    /// Findings, running first, then by descending severity.
    pub findings: Vec<FindingView>,
    /// Scan sources that failed.
    pub errors: Vec<String>,
}

/// A device under our control, as far as conflict matching needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDevice {
    /// Device id.
    pub id: DeviceId,
    /// Display name.
    pub name: String,
    /// Family id of the backend that detected it (`DeviceView::family`).
    pub family: String,
}

impl From<&DeviceView> for KnownDevice {
    fn from(view: &DeviceView) -> Self {
        Self {
            id: view.description.info.id.clone(),
            name: view.description.info.name.clone(),
            family: view.family.clone(),
        }
    }
}

/// The devices in `devices` that `finding` affects.
pub fn affected_devices(finding: &Finding, devices: &[KnownDevice]) -> Vec<AffectedDevice> {
    let all = finding.affects.iter().any(|a| a == AFFECTS_ALL);
    devices
        .iter()
        .filter(|d| all || finding.affects.contains(&d.family))
        .map(|d| AffectedDevice {
            id: d.id.clone(),
            name: d.name.clone(),
        })
        .collect()
}

/// What the panel shows of `report`. Processes that are not in `session`, the app's Windows session, are never offered
/// for closing.
pub fn scan_view(
    report: &ScanReport,
    devices: &[KnownDevice],
    settings: &ConflictSettings,
    session: Option<u32>,
) -> ConflictScan {
    let remembered = |name: &str| remembered_start_type(&settings.previous_start_types, name);
    ConflictScan {
        findings: report
            .findings
            .iter()
            .map(|f| FindingView {
                affected_devices: affected_devices(f, devices),
                dont_ask: settings.dont_ask.contains(&f.entry_id),
                close_targets: close_targets(f, session),
                autostart_on: f.autostart.iter().any(|i| i.can_turn_off()),
                can_reenable: !autostart_actions(f, true, remembered).is_empty(),
                finding: f.clone(),
            })
            .collect(),
        errors: report.errors.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use cc_conflicts::{
        Access, AutostartItem, AutostartLocation, Category, Evidence, ServiceKind, ServiceState, StartType,
    };
    use cc_core::family;

    use super::*;

    fn device(id: DeviceId, name: &str, family: &str) -> KnownDevice {
        KnownDevice {
            id,
            name: name.into(),
            family: family.into(),
        }
    }

    fn sample_finding(affects: &[&str]) -> Finding {
        Finding {
            entry_id: "ghub".into(),
            name: "G HUB".into(),
            vendor: "Logitech".into(),
            category: Category::VendorRgb,
            class: Class::VendorTool,
            severity: Severity::High,
            verified: true,
            access: vec![Access::Hid],
            affects: affects.iter().map(|s| (*s).to_owned()).collect(),
            note: String::new(),
            running: true,
            installed: true,
            evidence: vec![
                Evidence::Process {
                    pid: 42,
                    name: "lghub.exe".into(),
                    path: None,
                    session: Some(1),
                },
                Evidence::Service {
                    name: "LGHUBUpdaterService".into(),
                    state: ServiceState::Running,
                    kind: ServiceKind::Win32,
                },
            ],
            autostart: vec![
                AutostartItem {
                    location: AutostartLocation::HkcuRun,
                    name: "LGHUB".into(),
                    command: Some("x".into()),
                    enabled: true,
                    start_type: None,
                    toggleable: true,
                    needs_admin: false,
                },
                AutostartItem::service("LGHUBUpdaterService", Some(StartType::Manual)),
            ],
        }
    }

    fn devices() -> Vec<KnownDevice> {
        vec![
            device(DeviceId::hid(0x046D, 0x0A78, None), "G560", family::LOGITECH),
            device(
                DeviceId::hid(0x31E3, 0x1310, Some("X")),
                "Wooting",
                family::WOOTING,
            ),
            device(
                DeviceId::nvapi(0x2C02_10DE, 0x2095_10DE),
                "RTX 5080",
                family::NVIDIA_ILLUMINATION,
            ),
        ]
    }

    #[test]
    fn affected_by_family_and_all() {
        let names = |f: &Finding| -> Vec<String> {
            affected_devices(f, &devices())
                .into_iter()
                .map(|d| d.name)
                .collect()
        };
        assert_eq!(names(&sample_finding(&[family::LOGITECH])), ["G560"]);
        assert_eq!(names(&sample_finding(&[AFFECTS_ALL])).len(), 3);
        assert!(names(&sample_finding(&[family::MSI_MYSTIC_LIGHT])).is_empty());
    }

    #[test]
    fn view_says_what_can_be_done_about_a_finding() {
        let report = ScanReport {
            findings: vec![sample_finding(&[family::LOGITECH])],
            errors: vec!["services: denied".into()],
        };
        let settings = ConflictSettings {
            dont_ask: BTreeSet::from(["ghub".to_owned()]),
            previous_start_types: BTreeMap::from([("LGHUBUpdaterService".to_owned(), "auto".to_owned())]),
            ..ConflictSettings::default()
        };
        let scan = scan_view(&report, &devices(), &settings, Some(1));
        assert_eq!(scan.errors, ["services: denied"]);
        let [f] = scan.findings.as_slice() else {
            panic!("one finding: {:?}", scan.findings);
        };
        assert_eq!(f.finding.entry_id, "ghub");
        assert_eq!(f.affected_devices[0].name, "G560");
        assert!(f.dont_ask && f.autostart_on);
        assert!(f.can_reenable, "remembered Manual service");
        assert_eq!(
            f.close_targets,
            [
                CloseTarget::Process {
                    pid: 42,
                    name: "lghub.exe".into()
                },
                CloseTarget::Service {
                    name: "LGHUBUpdaterService".into()
                }
            ]
        );
    }
    #[test]
    fn what_interferes_now_or_comes_back() {
        let view = |finding: Finding| {
            let report = ScanReport {
                findings: vec![finding],
                errors: vec![],
            };
            let scan = scan_view(&report, &devices(), &ConflictSettings::default(), Some(1));
            let f = &scan.findings[0];
            (f.interferes(), f.comes_back())
        };
        let tool = sample_finding(&[family::LOGITECH]);
        assert_eq!(
            view(tool.clone()),
            (true, false),
            "a maker's tool may start with Windows"
        );
        let mut suite = tool.clone();
        suite.class = Class::Suite;
        assert_eq!(view(suite.clone()), (true, true));

        // closed: only a driver of it is still loaded
        suite.evidence = vec![Evidence::Driver {
            name: "SuiteDriver".into(),
            state: ServiceState::Running,
            path: None,
        }];
        assert_eq!(view(suite.clone()), (false, true));
        suite.autostart.clear();
        assert_eq!(view(suite), (false, false));

        let mut quiet = tool;
        quiet.severity = Severity::Medium;
        assert_eq!(view(quiet), (false, false), "it only reads");
    }
}
