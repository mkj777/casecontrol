//! The actions a click on "Close", "Close all" or "Start with Windows" turns into (ADR 0001 #12, #31, #50), and the
//! start types of services that are remembered for the way back.
//!
//! Everything here is pure: it takes a scan report and the remembered settings and returns the planned actions.
//! `conflict_actions` runs them.

use std::collections::{BTreeMap, BTreeSet};

use cc_conflicts::{
    Action, ActionOutcome, AutostartItem, Finding, PlannedAction, ScanReport, StartType, autostart_actions,
    close_actions,
};

/// Something "Close" ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloseTarget {
    /// A running process.
    Process {
        /// Process id.
        pid: u32,
        /// Executable name.
        name: String,
    },
    /// A running Win32 service (stopping it needs the permission prompt).
    Service {
        /// Service name.
        name: String,
    },
}

/// What "Close" ends for `finding`: its processes in `session` (when given) and its running Win32 services.
pub fn close_targets(finding: &Finding, session: Option<u32>) -> Vec<CloseTarget> {
    close_actions(finding, session)
        .into_iter()
        .filter_map(|a| match a {
            Action::TerminateProcess { pid, name } => Some(CloseTarget::Process { pid, name }),
            Action::StopService { name } => Some(CloseTarget::Service { name }),
            _ => None,
        })
        .collect()
}

/// What is to be done about one program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveItem {
    /// Catalogue id.
    pub entry_id: String,
    /// End what runs of it.
    pub close: bool,
    /// Keep it from starting with Windows.
    pub disable_autostart: bool,
}

/// Outcome of one action, as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionResult {
    /// Catalogue id.
    pub entry_id: String,
    /// What was done.
    pub action: Action,
    /// Success.
    pub ok: bool,
    /// Why it failed.
    pub error: Option<String>,
    /// Not confirmed yet (the elevated helper was still running); `ok` is `false`, a rescan shows the state.
    pub unknown: bool,
}

impl From<ActionOutcome> for ActionResult {
    fn from(o: ActionOutcome) -> Self {
        Self {
            entry_id: o.entry_id,
            action: o.action,
            ok: o.ok,
            error: o.error,
            unknown: o.unknown,
        }
    }
}

/// A plan: actions to run and items refused up front (with their reason).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// Actions to run.
    pub actions: Vec<PlannedAction>,
    /// Requests that could not be turned into actions: `(entry_id, reason)`.
    pub refused: Vec<(String, String)>,
}

/// Turns `items` into actions, checked against `report` (a fresh scan): each program must still run or start with
/// Windows. Closing ends processes and running services, turning autostart off every item that is on and can be.
pub fn plan_resolve(items: &[ResolveItem], report: &ScanReport, session: Option<u32>) -> Plan {
    let mut plan = Plan::default();
    let mut seen = BTreeSet::new();
    for item in items {
        if !seen.insert(item.entry_id.clone()) {
            continue;
        }
        let finding = report.findings.iter().find(|f| f.entry_id == item.entry_id);
        let there = |f: &&Finding| {
            !close_targets(f, session).is_empty() || f.autostart.iter().any(AutostartItem::can_turn_off)
        };
        let Some(finding) = finding.filter(there) else {
            plan.refused.push((
                item.entry_id.clone(),
                "This program is no longer running or starting with Windows.".to_owned(),
            ));
            continue;
        };
        let mut actions = Vec::new();
        if item.disable_autostart {
            actions.extend(autostart_actions(finding, false, |_| None));
        }
        if item.close {
            actions.extend(close_actions(finding, session));
        }
        plan.actions
            .extend(actions.into_iter().map(|action| PlannedAction {
                entry_id: item.entry_id.clone(),
                action,
            }));
    }
    plan
}

/// The actions that keep `entry_id` from starting with Windows, or let it start again.
pub fn plan_autostart(
    entry_id: &str,
    enabled: bool,
    report: &ScanReport,
    remembered: &BTreeMap<String, String>,
) -> Result<Vec<PlannedAction>, String> {
    let finding = report
        .findings
        .iter()
        .find(|f| f.entry_id == entry_id)
        .ok_or_else(|| format!("{entry_id:?} was not found by a fresh scan"))?;
    Ok(
        autostart_actions(finding, enabled, |name| remembered_start_type(remembered, name))
            .into_iter()
            .map(|action| PlannedAction {
                entry_id: entry_id.to_owned(),
                action,
            })
            .collect(),
    )
}

/// The lower-case name of a start type as stored in `conflicts.previous_start_types`.
pub fn start_type_name(st: StartType) -> &'static str {
    match st {
        StartType::Boot => "boot",
        StartType::System => "system",
        StartType::Auto => "auto",
        StartType::Manual => "manual",
        StartType::Disabled => "disabled",
    }
}

/// Parses a stored start type name.
pub fn parse_start_type(name: &str) -> Option<StartType> {
    Some(match name {
        "boot" => StartType::Boot,
        "system" => StartType::System,
        "auto" => StartType::Auto,
        "manual" => StartType::Manual,
        "disabled" => StartType::Disabled,
        _ => return None,
    })
}

/// The start type remembered for service `name` (service names compare case-insensitively).
pub fn remembered_start_type(remembered: &BTreeMap<String, String>, name: &str) -> Option<StartType> {
    remembered
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .and_then(|(_, v)| parse_start_type(v))
}

/// Updates the remembered start types for `actions` before they run: a service about to be set to Manual gets its
/// current start type (from `report`) remembered unless one is already stored. Returns the names it added.
pub fn remember_start_types(
    remembered: &mut BTreeMap<String, String>,
    actions: &[PlannedAction],
    report: &ScanReport,
) -> Vec<String> {
    let mut added = Vec::new();
    for planned in actions {
        let Action::SetServiceStartType {
            name,
            start_type: StartType::Manual,
        } = &planned.action
        else {
            continue;
        };
        if remembered_start_type(remembered, name).is_some() {
            continue;
        }
        let current = report
            .findings
            .iter()
            .filter(|f| f.entry_id == planned.entry_id)
            .flat_map(|f| &f.autostart)
            .find(|i| {
                i.location == cc_conflicts::AutostartLocation::Service && i.name.eq_ignore_ascii_case(name)
            })
            .and_then(|i| i.start_type);
        if let Some(st) = current {
            remembered.insert(name.clone(), start_type_name(st).to_owned());
            added.push(name.clone());
        }
    }
    added
}

/// Forgets the memories `newly` (service names remembered for this batch) whose change to Manual failed or did not
/// run, so a failed "Turn off" leaves no memory behind. Returns whether anything changed.
pub fn forget_failed_turn_off(
    remembered: &mut BTreeMap<String, String>,
    newly: &[String],
    outcomes: &[ActionOutcome],
) -> bool {
    let before = remembered.len();
    for name in newly {
        let succeeded = outcomes.iter().any(|o| {
            o.ok && matches!(&o.action, Action::SetServiceStartType { name: n, start_type: StartType::Manual }
                if n.eq_ignore_ascii_case(name))
        });
        if !succeeded {
            remembered.retain(|k, _| !k.eq_ignore_ascii_case(name));
        }
    }
    remembered.len() != before
}

/// Forgets the remembered start type of every service that was successfully set back from Manual. Returns whether
/// anything changed.
pub fn forget_restored(remembered: &mut BTreeMap<String, String>, outcomes: &[ActionOutcome]) -> bool {
    let before = remembered.len();
    for o in outcomes.iter().filter(|o| o.ok) {
        if let Action::SetServiceStartType { name, start_type } = &o.action
            && *start_type != StartType::Manual
        {
            remembered.retain(|k, _| !k.eq_ignore_ascii_case(name));
        }
    }
    remembered.len() != before
}

#[cfg(test)]
mod tests {
    use cc_conflicts::{
        Access, AutostartLocation, Category, Class, Evidence, ServiceKind, ServiceState, Severity,
    };
    use cc_core::family;

    use super::*;

    fn app_item(location: AutostartLocation, name: &str, enabled: bool) -> AutostartItem {
        AutostartItem {
            location,
            name: name.into(),
            command: Some(format!("\"C:\\x\\{name}.exe\"")),
            enabled,
            start_type: None,
            toggleable: location.approval_key().is_some(),
            needs_admin: location.needs_admin(),
        }
    }

    fn finding(id: &str, class: Class, affects: &[&str]) -> Finding {
        Finding {
            entry_id: id.into(),
            name: id.to_uppercase(),
            vendor: "V".into(),
            category: Category::RgbSuite,
            class,
            severity: Severity::High,
            verified: true,
            access: vec![Access::Hid],
            affects: affects.iter().map(|s| (*s).to_owned()).collect(),
            note: "n".into(),
            running: false,
            installed: true,
            evidence: vec![],
            autostart: vec![],
        }
    }

    /// SignalRGB as on the development machine: launcher in HKCU Run (on), service Auto and stopped, the kernel
    /// driver loaded, the app itself running.
    fn signalrgb() -> Finding {
        let mut f = finding("signalrgb", Class::Suite, &[family::WOOTING, family::LOGITECH]);
        f.running = true;
        f.evidence = vec![
            Evidence::Process {
                pid: 42,
                name: "SignalRgb.exe".into(),
                path: None,
                session: Some(1),
            },
            // Another user's SignalRGB: never a close target.
            Evidence::Process {
                pid: 43,
                name: "SignalRgb.exe".into(),
                path: None,
                session: Some(2),
            },
            Evidence::Service {
                name: "SignalRgb.Service".into(),
                state: ServiceState::Stopped,
                kind: ServiceKind::Win32,
            },
            Evidence::Driver {
                name: "SignalRgbDriver".into(),
                state: ServiceState::Running,
                path: None,
            },
        ];
        f.autostart = vec![
            app_item(AutostartLocation::HkcuRun, "SignalRgb", true),
            AutostartItem::service("SignalRgb.Service", Some(StartType::Auto)),
        ];
        f
    }

    /// OpenRGB: service Auto and running.
    fn openrgb() -> Finding {
        let mut f = finding("openrgb", Class::Suite, &["all"]);
        f.running = true;
        f.evidence = vec![Evidence::Service {
            name: "OpenRGB".into(),
            state: ServiceState::Running,
            kind: ServiceKind::Win32,
        }];
        f.autostart = vec![AutostartItem::service("OpenRGB", Some(StartType::Auto))];
        f
    }

    fn ghub() -> Finding {
        let mut f = finding("logitech_g_hub", Class::VendorTool, &[family::LOGITECH]);
        f.running = true;
        f.evidence = vec![Evidence::Process {
            pid: 7,
            name: "lghub.exe".into(),
            path: None,
            session: Some(1),
        }];
        f.autostart = vec![app_item(AutostartLocation::HkcuRun, "LGHUB", true)];
        f
    }

    fn report(findings: Vec<Finding>) -> ScanReport {
        ScanReport {
            findings,
            errors: vec![],
        }
    }

    fn item(entry: &str, close: bool, disable_autostart: bool) -> ResolveItem {
        ResolveItem {
            entry_id: entry.into(),
            close,
            disable_autostart,
        }
    }

    #[test]
    fn choices_turn_into_actions() {
        let r = report(vec![signalrgb(), openrgb(), ghub()]);
        let items = [
            item("signalrgb", true, true),
            item("openrgb", true, false),
            item("logitech_g_hub", true, false),
            item("nonexistent", true, true),
        ];
        let plan = plan_resolve(&items, &r, Some(1));
        let actions: Vec<(&str, &Action)> = plan
            .actions
            .iter()
            .map(|p| (p.entry_id.as_str(), &p.action))
            .collect();
        assert_eq!(
            actions,
            [
                (
                    "signalrgb",
                    &Action::SetStartupApproved {
                        location: AutostartLocation::HkcuRun,
                        name: "SignalRgb".into(),
                        enabled: false
                    }
                ),
                (
                    "signalrgb",
                    &Action::SetServiceStartType {
                        name: "SignalRgb.Service".into(),
                        start_type: StartType::Manual
                    }
                ),
                (
                    "signalrgb",
                    &Action::TerminateProcess {
                        pid: 42,
                        name: "SignalRgb.exe".into()
                    }
                ),
                (
                    "openrgb",
                    &Action::StopService {
                        name: "OpenRGB".into()
                    }
                ),
                (
                    "logitech_g_hub",
                    &Action::TerminateProcess {
                        pid: 7,
                        name: "lghub.exe".into()
                    }
                ),
            ]
        );
        let refused: Vec<&str> = plan.refused.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(refused, ["nonexistent"]);

        // nothing to do, nothing refused
        let plan = plan_resolve(&[item("signalrgb", false, false)], &r, Some(1));
        assert_eq!(plan, Plan::default());
    }

    #[test]
    fn a_program_that_is_gone_is_refused() {
        let mut gone = openrgb();
        gone.running = false;
        gone.evidence.clear();
        gone.autostart.clear();
        let items = [item("openrgb", true, false)];
        let plan = plan_resolve(&items, &report(vec![openrgb()]), Some(1));
        assert_eq!((plan.actions.len(), plan.refused.len()), (1, 0));
        let plan = plan_resolve(&items, &report(vec![gone]), Some(1));
        assert_eq!((plan.actions.len(), plan.refused.len()), (0, 1));
    }

    #[test]
    fn autostart_comes_back_with_the_remembered_start_type() {
        let mut f = signalrgb();
        f.autostart = vec![
            app_item(AutostartLocation::HkcuRun, "SignalRgb", false),
            AutostartItem::service("SignalRgb.Service", Some(StartType::Manual)),
        ];
        let r = report(vec![f, ghub()]);
        let none = BTreeMap::new();
        let on = plan_autostart("signalrgb", true, &r, &none).expect("found");
        assert_eq!(
            on.len(),
            1,
            "a Manual service CaseControl did not change is left alone"
        );
        let remembered = BTreeMap::from([("signalrgb.service".to_owned(), "auto".to_owned())]);
        let on = plan_autostart("signalrgb", true, &r, &remembered).expect("found");
        assert!(on.iter().any(|p| p.action
            == Action::SetServiceStartType {
                name: "SignalRgb.Service".into(),
                start_type: StartType::Auto
            }));
        let off = plan_autostart("logitech_g_hub", false, &r, &none).expect("found");
        assert_eq!(off.len(), 1);
        assert!(plan_autostart("nonexistent", false, &r, &none).is_err());
    }

    #[test]
    fn start_types_are_remembered_and_forgotten() {
        let r = report(vec![openrgb()]);
        let off = vec![PlannedAction {
            entry_id: "openrgb".into(),
            action: Action::SetServiceStartType {
                name: "OpenRGB".into(),
                start_type: StartType::Manual,
            },
        }];
        let mut remembered = BTreeMap::new();
        assert_eq!(remember_start_types(&mut remembered, &off, &r), ["OpenRGB"]);
        assert_eq!(remembered["OpenRGB"], "auto");
        // A second turn-off (e.g. after the user re-set it to Auto by hand) keeps the first memory.
        assert!(remember_start_types(&mut remembered, &off, &r).is_empty());

        let on = PlannedAction {
            entry_id: "openrgb".into(),
            action: Action::SetServiceStartType {
                name: "openrgb".into(),
                start_type: StartType::Auto,
            },
        };
        let failed = ActionOutcome::failure(&on, "denied");
        assert!(!forget_restored(&mut remembered, &[failed]));
        assert!(forget_restored(&mut remembered, &[ActionOutcome::success(&on)]));
        assert!(remembered.is_empty());
    }

    #[test]
    fn failed_turn_off_leaves_no_memory() {
        let r = report(vec![openrgb()]);
        let off = vec![PlannedAction {
            entry_id: "openrgb".into(),
            action: Action::SetServiceStartType {
                name: "OpenRGB".into(),
                start_type: StartType::Manual,
            },
        }];
        let mut remembered = BTreeMap::from([("Other".to_owned(), "auto".to_owned())]);
        let added = remember_start_types(&mut remembered, &off, &r);
        assert!(!forget_failed_turn_off(
            &mut remembered,
            &added,
            &[ActionOutcome::success(&off[0])]
        ));
        assert!(remembered.contains_key("OpenRGB"));

        remembered.remove("OpenRGB");
        let added = remember_start_types(&mut remembered, &off, &r);
        let declined = ActionOutcome::failure(&off[0], "the Windows permission prompt was declined");
        assert!(forget_failed_turn_off(&mut remembered, &added, &[declined]));
        assert_eq!(
            remembered.keys().collect::<Vec<_>>(),
            ["Other"],
            "older memories stay"
        );
        // Not run at all (no outcome) counts as failed too.
        let added = remember_start_types(&mut remembered, &off, &r);
        assert!(forget_failed_turn_off(&mut remembered, &added, &[]));
    }

    #[test]
    fn only_what_runs_in_this_session_is_closed() {
        assert_eq!(
            close_targets(&signalrgb(), Some(1)),
            [CloseTarget::Process {
                pid: 42,
                name: "SignalRgb.exe".into()
            }],
            "not the one of another user, not the stopped service, not the driver"
        );
        assert_eq!(
            close_targets(&openrgb(), Some(1)),
            [CloseTarget::Service {
                name: "OpenRGB".into()
            }]
        );
    }

    #[test]
    fn start_type_names_round_trip() {
        for st in [
            StartType::Boot,
            StartType::System,
            StartType::Auto,
            StartType::Manual,
            StartType::Disabled,
        ] {
            assert_eq!(parse_start_type(start_type_name(st)), Some(st));
        }
        assert_eq!(parse_start_type("Auto"), None);
    }
}
