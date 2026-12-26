//! The Conflicts page: other programs that may hold the same devices (ADR 0001 #12, #31, #36, #43).
//!
//! One table for everything that was found: what runs, by severity, then what does not run. A row has at most one
//! button of its own, the rest is in its menu, and unfolds to what was found. Nothing here changes without a click;
//! ending a program is asked about first.

use std::collections::BTreeSet;
use std::rc::Rc;

use cc_conflicts::{
    Action, AutostartItem, AutostartLocation, Class, Evidence, ServiceState, Severity, StartType,
};
use cc_ui::icons;
use cc_ui::style::{Align, Justify, Style};
use cc_ui::theme::{self, ICON_BUTTON, LG, MD, SM};
use cc_ui::ui::{Access, Id, Place, Role, Ui};
use cc_ui::widgets::{self as w, Button, Entry, IconButton, Tone};

use super::App;
use super::model::family_label;
use super::parts::{self, hidden_title};
use crate::commands;
use crate::conflict_actions::{self, ActionReport};
use crate::conflicts::{ConflictScan, FindingView};
use crate::startup::{ActionResult, CloseTarget};

/// Width of the last column: a small square button with the room of a cell on both sides.
const END: f32 = theme::CONTROL_SM + 2.0 * CELL;
/// Room at the left and right of a cell.
const CELL: f32 = 8.0;

/// What an action came to.
#[derive(Debug)]
struct Outcome {
    entry: String,
    tone: Tone,
    title: &'static str,
    lines: Vec<String>,
}

impl Outcome {
    fn of(entry: String, report: &ActionReport) -> Self {
        let results = &report.results;
        let failed = results.iter().any(|r| !r.ok && !r.unknown) || !report.refused.is_empty();
        let (tone, title) = if failed {
            (Tone::Error, "Some steps did not work.")
        } else if results.iter().any(|r| r.unknown) {
            (
                Tone::Warning,
                "Some steps are not confirmed yet. Scan again in a moment.",
            )
        } else {
            (Tone::Info, "Done.")
        };
        let mut lines: Vec<_> = results.iter().map(action_text).collect();
        lines.extend(report.refused.iter().map(|r| r.reason.clone()));
        if lines.is_empty() {
            lines.push("Nothing needed to change.".to_owned());
        }
        Self {
            entry,
            tone,
            title,
            lines,
        }
    }
}

/// The program or service that is asked about.
#[derive(Debug)]
struct Asking {
    entry: String,
    name: String,
    target: CloseTarget,
}

/// The state of the page.
#[derive(Debug, Default)]
pub struct Conflicts {
    scanning: bool,
    acting: bool,
    error: Option<String>,
    outcome: Option<Outcome>,
    /// The rows that are unfolded; they stay so over scans.
    unfolded: BTreeSet<String>,
    asking: Option<Asking>,
}

/// Something a row offers.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Do {
    End(CloseTarget, String),
    Autostart(bool),
}

impl Do {
    fn label(&self) -> &str {
        match self {
            Self::End(_, label) => label,
            Self::Autostart(false) => "Turn off autostart",
            Self::Autostart(true) => "Re-enable autostart",
        }
    }
}

/// What a finding offers, in order of use. Several processes can share a name; then the id tells them apart.
fn actions(f: &FindingView) -> Vec<Do> {
    let label = |t: &CloseTarget| match t {
        CloseTarget::Process { name, .. } => format!("End process {name}"),
        CloseTarget::Service { name } => format!("Stop service {name}"),
    };
    let mut out: Vec<_> = f
        .close_targets
        .iter()
        .map(|t| {
            let name = label(t);
            let shared = f.close_targets.iter().filter(|o| label(o) == name).count() > 1;
            match t {
                CloseTarget::Process { pid, .. } if shared => {
                    Do::End(t.clone(), format!("{name} (process {pid})"))
                }
                _ => Do::End(t.clone(), name),
            }
        })
        .collect();
    if f.autostart_on {
        out.push(Do::Autostart(false));
    }
    if f.can_reenable {
        out.push(Do::Autostart(true));
    }
    out
}

/// The list in its groups: what runs, by severity, and at the end what does not, the most severe first.
fn groups(scan: &ConflictScan) -> Vec<(&'static str, Vec<&FindingView>)> {
    const ORDER: [(Severity, &str); 4] = [
        (Severity::High, "High"),
        (Severity::Medium, "Medium"),
        (Severity::Low, "Low"),
        (Severity::Info, "Info"),
    ];
    let of = |severity, running| {
        let all = scan.findings.iter();
        all.filter(move |f| f.finding.severity == severity && f.finding.running == running)
    };
    let mut out: Vec<(_, Vec<_>)> = ORDER
        .iter()
        .map(|(s, name)| (*name, of(*s, true).collect()))
        .collect();
    out.push((
        "Not running",
        ORDER.iter().flat_map(|(s, _)| of(*s, false)).collect(),
    ));
    out.retain(|(_, rows)| !rows.is_empty());
    out
}

/// Where the columns of the table stand: as wide as their widest cell, and what is left goes to the names.
struct Columns {
    status: f32,
    name: f32,
    affected: f32,
    actions: f32,
}

impl Columns {
    fn of(ui: &mut Ui, width: f32, scan: &ConflictScan) -> Self {
        let (mut status, mut actions_w) = (0.0_f32, 0.0_f32);
        let line = 2.0 * ui.hair(1.0);
        for f in &scan.findings {
            status = status.max(ui.measure(status_text(f), SM) + 16.0 + line);
            let all = actions(f);
            let mut w = ICON_BUTTON;
            if let Some(first @ Do::Autostart(_)) = all.first() {
                w += ui.measure(first.label(), MD) + 24.0 + line + CELL;
            }
            if all.len() > 1 {
                w += ICON_BUTTON + CELL;
            }
            actions_w = actions_w.max(w);
        }
        let (status, actions) = (status + 2.0 * CELL, actions_w + 2.0 * CELL);
        let rest = (width - status - actions - END).max(0.0);
        Self {
            status,
            name: rest * 0.4,
            affected: rest * 0.6,
            actions,
        }
    }
}

fn status_text(f: &FindingView) -> &'static str {
    if f.finding.running {
        "Running"
    } else {
        "Not running"
    }
}

impl App {
    /// Takes a scan from wherever it comes: the page, the check at the start or after an action.
    pub(super) fn take_scan(&mut self, scan: ConflictScan) {
        self.scan = Some(Rc::new(scan));
    }

    /// Opens the page: old messages go, and it scans.
    pub(super) fn open_conflicts(&mut self) {
        (self.conflicts.error, self.conflicts.outcome) = (None, None);
        self.scan_conflicts();
    }

    fn scan_conflicts(&mut self) {
        if self.conflicts.scanning {
            return;
        }
        self.conflicts.scanning = true;
        self.conflicts.error = None;
        self.core.job(
            "cc-conflicts",
            |core| conflict_actions::scan_and_keep(&core.state),
            |app, scan| {
                app.conflicts.scanning = false;
                app.take_scan(scan);
            },
        );
    }

    pub(super) fn conflicts_page(&mut self, ui: &mut Ui, width: f32) {
        hidden_title(ui, "Conflicts");
        let scanning = self.conflicts.scanning;
        ui.boxed(Style::row(), |ui| {
            let label = if scanning { "Scanning…" } else { "Scan" };
            let scan = Button::new(label).key(ui.id("scan")).disabled(scanning);
            if scan.show(ui) {
                self.scan_conflicts();
            }
        });
        ui.space(0.0, 40.0);
        let scan = self.scan.clone();
        let mut page = std::mem::take(&mut self.conflicts);
        page.messages(ui, scan.as_deref());
        match scan.as_deref() {
            None if scanning => ui.text("Scanning…", MD, theme::TEXT_MUTED),
            None => {}
            Some(scan) if scan.findings.is_empty() => w::empty_state(ui, "Nothing found", |ui| {
                ui.text_wrap(
                    "No other software competes for your devices.",
                    MD,
                    theme::TEXT_MUTED,
                );
            }),
            Some(scan) => page.table(self, ui, width, scan),
        }
        page.question(self, ui);
        self.conflicts = page;
    }

    /// Runs an action on the program `entry` and shows below its row what came of it.
    fn act(
        &mut self,
        page: &mut Conflicts,
        entry: String,
        run: impl FnOnce(&crate::state::AppState, &str) -> Result<ActionReport, String> + Send + 'static,
    ) {
        page.acting = true;
        (page.error, page.outcome) = (None, None);
        self.core.job(
            "cc-action",
            move |core| (run(&core.state, &entry), entry),
            |app, (done, entry)| {
                let page = &mut app.conflicts;
                (page.acting, page.asking) = (false, None);
                match done {
                    Ok(report) => {
                        page.outcome = Some(Outcome::of(entry, &report));
                        app.take_scan(report.scan);
                    }
                    Err(err) => page.error = Some(err),
                }
            },
        );
    }

    /// "Don't ask again at start". The switch moves at once and back if it could not be saved.
    fn dont_ask(&mut self, page: &mut Conflicts, entry: String, on: bool) {
        page.error = None;
        if let Some(scan) = &mut self.scan {
            let findings = &mut Rc::make_mut(scan).findings;
            for f in findings.iter_mut().filter(|f| f.finding.entry_id == entry) {
                f.dont_ask = on;
            }
        }
        self.core.job(
            "cc-settings",
            move |core| {
                commands::set_dont_ask(&core.state, &entry, on).map_err(|err| {
                    (
                        err,
                        core.state
                            .last_scan()
                            .map(|r| conflict_actions::conflict_view(&core.state, &r)),
                    )
                })
            },
            |app, saved| match saved {
                Ok(scan) => app.take_scan(scan),
                Err((err, before)) => {
                    app.conflicts.error = Some(err);
                    if let Some(before) = before {
                        app.take_scan(before);
                    }
                }
            },
        );
    }
}

impl Conflicts {
    /// What went wrong, and the outcome of an action whose row is gone.
    fn messages(&self, ui: &mut Ui, scan: Option<&ConflictScan>) {
        let known =
            |entry: &str| scan.is_some_and(|s| s.findings.iter().any(|f| f.finding.entry_id == entry));
        let outcome = self.outcome.as_ref().filter(|o| !known(&o.entry));
        let errors = scan.map_or(&[][..], |s| &s.errors);
        if self.error.is_none() && outcome.is_none() && errors.is_empty() {
            return;
        }
        ui.boxed(Style::col().gap(12.0).pads(0.0, 0.0, 0.0, 24.0), |ui| {
            if let Some((tone, text, details)) = parts::error(&self.error) {
                w::notice(ui, tone, text, details);
            }
            if let Some(o) = outcome {
                notice(ui, o.tone, o.title, &o.lines);
            }
            if !errors.is_empty() {
                let text = "Parts of the scan failed, so the list may be incomplete:";
                notice(ui, Tone::Warning, text, errors);
            }
        });
    }

    fn table(&mut self, app: &mut App, ui: &mut Ui, width: f32, scan: &ConflictScan) {
        let columns = Columns::of(ui, width, scan);
        let access = Access::new(Role::Table, "Conflicts");
        ui.told(Id::NONE, Style::col(), access, |ui| {
            for (i, (name, rows)) in groups(scan).into_iter().enumerate() {
                if i > 0 {
                    ui.space(0.0, 40.0);
                }
                w::heading(ui, name);
                ui.space(0.0, 16.0);
                for (i, f) in rows.into_iter().enumerate() {
                    self.row(app, ui, f, &columns, i == 0);
                }
            }
        });
    }

    fn row(&mut self, app: &mut App, ui: &mut Ui, f: &FindingView, columns: &Columns, first: bool) {
        let entry = &f.finding.entry_id;
        let mut style = Style::col().line_bottom(theme::BORDER);
        if first {
            style = style.line_top(theme::BORDER);
        }
        let access = Access::new(Role::Row, f.finding.name.as_str()).value(status_text(f));
        ui.told(ui.id(entry), style, access, |ui| {
            let cell = |w: f32| Style::col().w(w).rigid().pad2(CELL, 0.0);
            let least = 72.0 - ui.hair(1.0);
            ui.boxed(Style::row().min_h(least).pad2(0.0, 16.0), |ui| {
                ui.boxed(cell(columns.status).align(Align::Start), |ui| {
                    let (color, line) = if f.finding.running {
                        (theme::WARNING, theme::WARNING)
                    } else {
                        (theme::TEXT_MUTED, theme::BORDER_STRONG)
                    };
                    w::badge(ui, status_text(f), color, line);
                });
                ui.boxed(cell(columns.name), |ui| {
                    ui.text_wrap(&f.finding.name, LG, theme::TEXT)
                });
                ui.boxed(cell(columns.affected), |ui| {
                    let names: Vec<_> = f.affected_devices.iter().map(|d| d.name.as_str()).collect();
                    let text = if names.is_empty() {
                        "None of your detected devices".to_owned()
                    } else {
                        names.join(", ")
                    };
                    ui.text_wrap(&text, SM, theme::TEXT_MUTED);
                });
                self.buttons(app, ui, f, columns);
            });
            let full = Style::col().gap(16.0).pads(CELL, 0.0, CELL, 16.0);
            if let Some(o) = self.outcome.as_ref().filter(|o| o.entry == *entry) {
                ui.boxed(full, |ui| notice(ui, o.tone, o.title, &o.lines));
            }
            if self.unfolded.contains(entry) {
                ui.boxed(full, |ui| details(self, app, ui, f));
            }
        });
    }

    /// The first action as a button, the others in a menu, and the chevron. What ends something is red and last.
    fn buttons(&mut self, app: &mut App, ui: &mut Ui, f: &FindingView, columns: &Columns) {
        const MORE: &str = "More actions";
        let entry = &f.finding.entry_id;
        let all = actions(f);
        let mut chosen = None;
        let group = Style::row().w(columns.actions).rigid().gap(CELL).pad2(CELL, 0.0);
        ui.boxed(group.justify(Justify::End), |ui| {
            if let Some(first @ Do::Autostart(on)) = all.first() {
                let button = Button::new(first.label()).small().disabled(self.acting);
                if (if *on { button.ghost() } else { button }).show(ui) {
                    chosen = Some(0);
                }
            }
            if all.len() > 1 {
                let id = ui.id(MORE);
                let more = IconButton::new(MORE, &icons::ELLIPSIS);
                if more.expanded(ui.is_open(id)).disabled(self.acting).show(ui) {
                    ui.open(id, None, true);
                }
                let off = self.acting;
                let entries: Vec<_> = all[1..]
                    .iter()
                    .map(|a| Entry::new(a.label()).disabled(off, ""))
                    .collect();
                let place = Place::Below(id, Align::End, 4.0);
                chosen = chosen.or(w::menu(ui, id, MORE, place, 0.0, &entries).map(|i| i + 1));
            }
            let open = self.unfolded.contains(entry);
            let (name, icon) = if open {
                ("Hide details", &icons::CHEVRON_UP)
            } else {
                ("Show details", &icons::CHEVRON_DOWN)
            };
            if IconButton::new(name, icon)
                .key(ui.id("details"))
                .expanded(open)
                .show(ui)
            {
                if open {
                    self.unfolded.remove(entry);
                } else {
                    self.unfolded.insert(entry.clone());
                }
            }
        });
        ui.boxed(Style::row().w(END).rigid().justify(Justify::Center), |ui| {
            if let Some(first @ Do::End(..)) = all.first() {
                let end = Button::new(first.label())
                    .danger()
                    .small()
                    .square(&icons::CIRCLE_STOP);
                if end.disabled(self.acting).show(ui) {
                    chosen = Some(0);
                }
            }
        });
        match chosen.and_then(|i| all.into_iter().nth(i)) {
            Some(Do::End(target, _)) => {
                self.asking = Some(Asking {
                    entry: entry.clone(),
                    name: f.finding.name.clone(),
                    target,
                });
            }
            Some(Do::Autostart(on)) => app.act(self, entry.clone(), move |state, entry| {
                commands::set_autostart(state, entry, on)
            }),
            None => {}
        }
    }

    fn question(&mut self, app: &mut App, ui: &mut Ui) {
        let Some(Asking {
            entry,
            name: of,
            target,
        }) = &self.asking
        else {
            return;
        };
        let (title, label, text) = match target {
            CloseTarget::Process { pid, name } => (
                "End process?",
                "End process",
                [
                    format!(
                        "CaseControl will end {name} (process {pid}) of {of}. Unsaved work in it is lost. If Windows \
                         does not allow it, a permission prompt appears."
                    ),
                    "It may start again the next time you sign in unless you turn off its autostart."
                        .to_owned(),
                ],
            ),
            CloseTarget::Service { name } => (
                "Stop service?",
                "Stop service",
                [
                    format!(
                        "Windows will ask for administrator permission, then CaseControl stops the service {name} of \
                         {of}."
                    ),
                    "It starts again with the next restart unless you turn off its autostart.".to_owned(),
                ],
            ),
        };
        match w::confirm(ui, title, &[&text[0], &text[1]], label, true, self.acting) {
            Some(true) => {
                let (entry, target) = (entry.clone(), target.clone());
                app.act(self, entry, move |state, entry| {
                    commands::close_program(state, entry, &[target])
                });
            }
            Some(false) => self.asking = None,
            None => {}
        }
    }
}

/// A message whose lines can be copied.
fn notice(ui: &mut Ui, tone: Tone, title: &str, lines: &[String]) {
    w::notice_with(ui, tone, title, &[], |ui| {
        for (i, line) in lines.iter().enumerate() {
            ui.text_select(("line", i), line, SM, theme::TEXT_MUTED);
        }
    });
}

/// What a row unfolds to.
fn details(page: &mut Conflicts, app: &mut App, ui: &mut Ui, f: &FindingView) {
    let finding = &f.finding;
    if !finding.note.is_empty() {
        let measure = ui.measure("0", MD) * 60.0;
        ui.boxed(Style::col().max_w(measure), |ui| {
            ui.text_wrap(&finding.note, MD, theme::TEXT_MUTED);
        });
    }
    let mut names = vec!["Vendor", "Device families", "Found"];
    if !finding.autostart.is_empty() {
        names.push("Starts with Windows");
    }
    w::pairs(ui, SM, &names, |ui, i| match i {
        0 => ui.text_wrap(&finding.vendor, SM, theme::TEXT),
        1 => {
            let all = finding.affects.iter().any(|a| a == cc_conflicts::AFFECTS_ALL);
            let families: Vec<_> = finding.affects.iter().map(|a| family_label(a)).collect();
            let text = if all {
                "All device families".to_owned()
            } else {
                families.join(", ")
            };
            ui.text_wrap(&text, SM, theme::TEXT);
        }
        2 => {
            for (i, e) in finding.evidence.iter().enumerate() {
                ui.text_select(("found", i), &evidence_text(e), SM, theme::TEXT);
            }
        }
        _ => {
            for (i, item) in finding.autostart.iter().enumerate() {
                ui.text_select(("starts", i), &autostart_text(item), SM, theme::TEXT);
                if let Some(command) = &item.command {
                    ui.text_select(("command", i), command, SM.mono(), theme::TEXT_MUTED);
                }
            }
        }
    });
    let prompts = |to: bool| {
        let mut items = finding.autostart.iter();
        items.any(|i| i.toggleable && i.enabled != to && i.needs_admin)
    };
    if (f.autostart_on && prompts(false)) || (f.can_reenable && prompts(true)) {
        let text = "Changing autostart here shows a Windows permission prompt.";
        ui.text_wrap(text, SM, theme::TEXT_MUTED);
    }
    if finding.class == Class::Suite
        && let Some(on) = w::switch(ui, "Don't ask again at start", "", f.dont_ask, false)
    {
        app.dont_ask(page, finding.entry_id.clone(), on);
    }
}

fn state_text(state: ServiceState) -> String {
    match state {
        ServiceState::Running => "running".to_owned(),
        ServiceState::Stopped => "stopped".to_owned(),
        ServiceState::Other(n) => format!("state {n}"),
    }
}

fn evidence_text(e: &Evidence) -> String {
    match e {
        Evidence::Process { pid, name, .. } => format!("Process {name} (pid {pid}) is running"),
        Evidence::Service { name, state, .. } => format!("Service {name} is {}", state_text(*state)),
        Evidence::Driver { name, state, .. } if *state == ServiceState::Running => {
            format!("Driver {name} is loaded")
        }
        Evidence::Driver { name, state, .. } => format!("Driver {name} is {}", state_text(*state)),
        Evidence::Installed {
            display_name,
            version,
            ..
        } => match version {
            Some(version) => format!("Installed: {display_name} {version}"),
            None => format!("Installed: {display_name}"),
        },
        Evidence::Path(path) => format!("Found at {path}"),
        Evidence::DynamicLighting(d) => {
            let on = if d.ambient_enabled { "on" } else { "off" };
            let mut text = format!("Windows Dynamic Lighting background control is {on}");
            if !d.providers.is_empty() {
                text += &format!("; providers: {}", d.providers.join(", "));
            }
            text
        }
        Evidence::OpenRgbPort => "An OpenRGB server answers on port 6742".to_owned(),
    }
}

/// "SignalRgb (Run key, this user): on" or "Service OpenRGB: starts automatically".
fn autostart_text(item: &AutostartItem) -> String {
    use AutostartLocation as L;
    let place = match item.location {
        L::HkcuRun => "Run key, this user",
        L::HkcuRunOnce => "RunOnce key, this user",
        L::HklmRun => "Run key, all users",
        L::HklmRunOnce => "RunOnce key, all users",
        L::HklmRun32 => "Run key, all users (32-bit)",
        L::HklmRunOnce32 => "RunOnce key, all users (32-bit)",
        L::UserStartupFolder => "Startup folder, this user",
        L::CommonStartupFolder => "Startup folder, all users",
        L::Service => {
            let how = match item.start_type {
                Some(StartType::Boot) => "starts at boot",
                Some(StartType::System) => "starts with the system",
                Some(StartType::Auto) => "starts automatically",
                Some(StartType::Manual) => "starts manually",
                Some(StartType::Disabled) => "disabled",
                None => "start type unknown",
            };
            return format!("Service {}: {how}", item.name);
        }
    };
    format!(
        "{} ({place}): {}",
        item.name,
        if item.enabled { "on" } else { "off" }
    )
}

/// What an action did: in the past tense if it worked, else as "Could not …" with the reason.
pub fn action_text(r: &ActionResult) -> String {
    let (did, failed) = match &r.action {
        Action::TerminateProcess { name, .. } => (format!("Ended {name}"), format!("end {name}")),
        Action::StopService { name } => (format!("Stopped service {name}"), format!("stop service {name}")),
        Action::SetServiceStartType { name, start_type } if *start_type == StartType::Manual => (
            format!("Service {name} now starts manually"),
            format!("set service {name} to start manually"),
        ),
        Action::SetServiceStartType { name, .. } => (
            format!("Service {name} starts automatically again"),
            format!("set service {name} to start automatically"),
        ),
        Action::SetStartupApproved {
            name, enabled: true, ..
        } => (
            format!("{name} starts with Windows again"),
            format!("turn autostart of {name} back on"),
        ),
        Action::SetStartupApproved { name, .. } => (
            format!("{name} no longer starts with Windows"),
            format!("turn off autostart of {name}"),
        ),
        Action::RegisterBootTask {} => (
            "Created the start-up task".to_owned(),
            "create the start-up task".to_owned(),
        ),
        Action::RemoveBootTask {} => (
            "Removed the start-up task".to_owned(),
            "remove the start-up task".to_owned(),
        ),
    };
    match &r.error {
        _ if r.ok => did,
        _ if r.unknown => format!("Not confirmed yet: {failed}"),
        Some(why) => format!("Could not {failed}: {why}"),
        None => format!("Could not {failed}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(action: Action, ok: bool, unknown: bool, error: Option<&str>) -> ActionResult {
        ActionResult {
            entry_id: "x".into(),
            action,
            ok,
            error: error.map(str::to_owned),
            unknown,
        }
    }

    #[test]
    fn results_are_sentences() {
        let end = |ok, unknown, error| {
            let action = Action::TerminateProcess {
                pid: 1,
                name: "a.exe".into(),
            };
            action_text(&result(action, ok, unknown, error))
        };
        assert_eq!(end(true, false, None), "Ended a.exe");
        assert_eq!(
            end(false, false, Some("access denied")),
            "Could not end a.exe: access denied"
        );
        assert_eq!(
            end(false, true, Some("still running")),
            "Not confirmed yet: end a.exe"
        );
        let manual = Action::SetServiceStartType {
            name: "S".into(),
            start_type: StartType::Manual,
        };
        assert_eq!(
            action_text(&result(manual, true, false, None)),
            "Service S now starts manually"
        );
    }

    #[test]
    fn processes_with_the_same_name_are_told_apart() {
        let app = super::super::tests::app();
        let scan = app.core.state.last_scan();
        assert!(scan.is_none());
        let scan = conflict_actions::scan_and_keep(&app.core.state);
        let mut f = scan.findings[0].clone();
        f.close_targets = vec![
            CloseTarget::Process {
                pid: 7,
                name: "a.exe".into(),
            },
            CloseTarget::Process {
                pid: 8,
                name: "a.exe".into(),
            },
            CloseTarget::Service { name: "S".into() },
        ];
        let labels: Vec<_> = actions(&f).iter().map(|a| a.label().to_owned()).collect();
        assert_eq!(
            labels[..3],
            [
                "End process a.exe (process 7)",
                "End process a.exe (process 8)",
                "Stop service S"
            ]
        );
    }

    #[test]
    fn what_runs_comes_first_by_severity() {
        let app = super::super::tests::app();
        let scan = conflict_actions::scan_and_keep(&app.core.state);
        let groups = groups(&scan);
        let names: Vec<_> = groups.iter().map(|g| g.0).collect();
        assert_eq!(names, ["High", "Medium", "Info", "Not running"]);
        assert!(groups[3].1.iter().all(|f| !f.finding.running));
        let count: usize = groups.iter().map(|g| g.1.len()).sum();
        assert_eq!(
            count,
            scan.findings.len(),
            "every finding is in exactly one group"
        );
    }
}
