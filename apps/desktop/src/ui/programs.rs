//! Other programs that hold the same devices (ADR 0001 #12, #31, #36, #43, #50): what interferes now, what else was
//! found, and what can be done about each. Nothing here changes without a click.
//!
//! The view opens by itself once after a start at which a lighting suite interferes.

use std::collections::BTreeSet;
use std::rc::Rc;

use cc_conflicts::{
    Action, AutostartItem, AutostartLocation, Class, Evidence, ServiceState, Severity, StartType,
};
use cc_ui::geom::Color;
use cc_ui::icons;
use cc_ui::style::{Align, Style};
use cc_ui::theme::{self, MD, SM};
use cc_ui::ui::{Access, Command, Id, Role, Ui};
use cc_ui::widgets::{self as w, Button, IconButton, Tone};

use super::App;
use super::home::{GAP, OUT, SIDE};
use super::model::family_label;
use super::parts::{header, notice};
use crate::commands;
use crate::conflict_actions::{self, ActionReport};
use crate::conflict_plan::{ActionResult, CloseTarget, ResolveItem};
use crate::conflicts::{ConflictScan, FindingView};
use crate::state::AppState;

/// What an action came to.
#[derive(Debug)]
struct Outcome {
    tone: Tone,
    title: String,
    lines: Vec<String>,
}

impl Outcome {
    /// What came of an action. If all of it worked, that is a sentence or two about the programs, by their names in the
    /// scan `before`; else every step that did not.
    fn of(report: &ActionReport, before: Option<&ConflictScan>) -> Self {
        let results = &report.results;
        let failed = results.iter().any(|r| !r.ok && !r.unknown) || !report.refused.is_empty();
        let missing = results.iter().filter(|r| !r.ok).map(action_text);
        let missing: Vec<_> = missing
            .chain(report.refused.iter().map(|r| r.reason.clone()))
            .collect();
        if !missing.is_empty() {
            let (tone, title) = if failed {
                (Tone::Error, "Some steps did not work.")
            } else {
                (
                    Tone::Warning,
                    "Some steps are not confirmed yet. Look again in a moment.",
                )
            };
            return Self {
                tone,
                title: title.to_owned(),
                lines: missing,
            };
        }
        let programs = |what: fn(&Action) -> bool| {
            let mut names: Vec<&str> = Vec::new();
            for r in results.iter().filter(|r| what(&r.action)) {
                let mut scans = before.into_iter().chain([&report.scan]);
                let finding =
                    scans.find_map(|s| s.findings.iter().find(|f| f.finding.entry_id == r.entry_id));
                let name = finding.map_or(r.entry_id.as_str(), |f| f.finding.name.as_str());
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            names
        };
        let closed = programs(|a| matches!(a, Action::TerminateProcess { .. } | Action::StopService { .. }));
        let kept_off = programs(|a| match a {
            Action::SetServiceStartType { start_type, .. } => *start_type == StartType::Manual,
            Action::SetStartupApproved { enabled, .. } => !enabled,
            _ => false,
        });
        let back_on = programs(|a| match a {
            Action::SetServiceStartType { start_type, .. } => *start_type != StartType::Manual,
            Action::SetStartupApproved { enabled, .. } => *enabled,
            _ => false,
        });
        let mut said = Vec::new();
        if !closed.is_empty() {
            said.push(format!("Closed {}.", list(&closed)));
        }
        if !kept_off.is_empty() {
            let who = match closed.len() {
                1 if closed == kept_off => "It".to_owned(),
                n if n > 1 && closed == kept_off => "They".to_owned(),
                _ => list(&kept_off),
            };
            let s = if kept_off.len() == 1 { "s" } else { "" };
            said.push(format!("{who} no longer start{s} with Windows."));
        }
        if !back_on.is_empty() {
            let s = if back_on.len() == 1 { "s" } else { "" };
            said.push(format!("{} start{s} with Windows again.", list(&back_on)));
        }
        let title = if said.is_empty() {
            "Nothing needed to change.".to_owned()
        } else {
            said.remove(0)
        };
        Self {
            tone: Tone::Info,
            title,
            lines: said,
        }
    }
}

/// "a", "a and b", "a, b and c".
fn list(names: &[&str]) -> String {
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The program that is asked about.
#[derive(Debug)]
struct Asking {
    entry: String,
    name: String,
    /// What is ended.
    what: Vec<String>,
    /// Windows asks for permission.
    prompts: bool,
    /// It can be kept from starting with Windows, and whether it is to be.
    keep_off: Option<bool>,
}

/// The state of the view.
#[derive(Debug, Default)]
pub struct Programs {
    scanning: bool,
    /// Programs are being closed; Windows may be asking for permission meanwhile.
    pub acting: bool,
    outcome: Option<Outcome>,
    /// The programs whose details are shown; they stay so over scans.
    unfolded: BTreeSet<String>,
    asking: Option<Asking>,
    /// The view opened by itself.
    pub by_itself: bool,
}

/// The programs in their groups.
#[derive(Debug, Default)]
struct Groups<'a> {
    /// They light the same devices, now or again after the next start, and nobody said that this is fine.
    interfering: Vec<&'a FindingView>,
    running: Vec<&'a FindingView>,
    others: Vec<&'a FindingView>,
}

impl App {
    /// Takes a scan from wherever it comes: the view, the check at the start or after an action.
    pub(super) fn take_scan(&mut self, scan: ConflictScan) {
        self.scan = Some(Rc::new(scan));
    }

    /// Opens the view: old news go, and it looks again.
    pub(super) fn open_programs(&mut self) {
        (self.programs.outcome, self.programs.asking) = (None, None);
        self.look_for_programs();
    }

    fn look_for_programs(&mut self) {
        if self.programs.scanning {
            return;
        }
        self.programs.scanning = true;
        self.core.job(
            "cc-conflicts",
            |core| conflict_actions::scan_and_keep(&core.state),
            |app, scan| {
                app.programs.scanning = false;
                app.take_scan(scan);
            },
        );
    }

    fn groups<'a>(&self, scan: &'a ConflictScan) -> Groups<'a> {
        let mut out = Groups::default();
        for f in &scan.findings {
            let ours = f.affected_devices.iter().any(|d| !self.is_hidden(&d.id));
            let group = if ours && !f.dont_ask && (f.interferes() || f.comes_back()) {
                &mut out.interfering
            } else if f.finding.running {
                &mut out.running
            } else {
                &mut out.others
            };
            group.push(f);
        }
        out
    }

    /// How many lighting suites interfere. The panel opens by itself for them, but not for the tools of the makers.
    pub(super) fn rival_suites(&self) -> usize {
        let Some(scan) = &self.scan else {
            return 0;
        };
        let all = self.groups(scan).interfering;
        all.iter().filter(|f| f.finding.class == Class::Suite).count()
    }

    /// The line about programs at the bottom of the first view, if there is something to say.
    pub(super) fn interfering(&self) -> Option<(String, Color)> {
        let scan = self.scan.as_ref()?;
        let all = self.groups(scan).interfering;
        let names = |all: Vec<&str>, one: &str, some: &str| match all.as_slice() {
            [] => None,
            [name] if one.starts_with(' ') => Some(format!("{name}{one}")),
            [_] => Some(one.to_owned()),
            all => Some(format!("{} {some}", all.len())),
        };
        let now = all.iter().filter(|f| f.interferes());
        let now = now.map(|f| f.finding.name.as_str()).collect();
        if let Some(text) = names(now, "1 program interferes", "programs interfere") {
            return Some((text, theme::WARNING));
        }
        let later = all.iter().map(|f| f.finding.name.as_str()).collect();
        let text = names(later, " starts with Windows", "programs start with Windows")?;
        Some((text, theme::TEXT_MUTED))
    }

    pub(super) fn programs_page(&mut self, ui: &mut Ui) {
        let scan = self.scan.clone();
        let mut page = std::mem::take(&mut self.programs);
        ui.boxed(Style::col().rigid().gap(GAP).pads(SIDE, SIDE, SIDE, 0.0), |ui| {
            let any = scan
                .as_deref()
                .is_some_and(|s| !self.groups(s).interfering.is_empty());
            let title = if any {
                "Programs that interfere"
            } else {
                "Other lighting software"
            };
            header(self, ui, title, |app, ui| {
                let name = if page.scanning { "Looking…" } else { "Look again" };
                let again = IconButton::new(name, &icons::REFRESH_CW).key(ui.id("look again"));
                if again
                    .disabled(page.scanning || page.acting)
                    .tooltip(Align::End)
                    .show(ui)
                {
                    page.outcome = None;
                    std::mem::swap(&mut app.programs, &mut page);
                    app.look_for_programs();
                    std::mem::swap(&mut app.programs, &mut page);
                }
            });
        });
        let list = Style::col().fill().scroll().gap(GAP).pads(SIDE, GAP, SIDE, SIDE);
        ui.named(ui.id(("programs", self.visits)), list, |ui| {
            self.messages(ui);
            if let Some(o) = &page.outcome {
                notice(ui, o.tone, &o.title, &o.lines);
            }
            let Some(scan) = scan.as_deref() else {
                return ui.text("Looking…", MD, theme::TEXT_MUTED);
            };
            if !scan.errors.is_empty() {
                let text = "Parts of the search failed, so something may be missing:";
                notice(ui, Tone::Warning, text, &scan.errors);
            }
            page.list(self, ui, scan);
        });
        page.question(self, ui);
        self.programs = page;
    }

    /// Runs an action on programs and shows what came of it.
    fn act(
        &mut self,
        page: &mut Programs,
        run: impl FnOnce(&AppState) -> Result<ActionReport, String> + Send + 'static,
    ) {
        page.acting = true;
        page.outcome = None;
        self.error = None;
        self.core.job(
            "cc-action",
            move |core| run(&core.state),
            |app, done| {
                (app.programs.acting, app.programs.asking) = (false, None);
                match done {
                    Ok(report) => {
                        app.programs.outcome = Some(Outcome::of(&report, app.scan.as_deref()));
                        app.take_scan(report.scan);
                    }
                    Err(err) => app.error = Some(err),
                }
            },
        );
    }

    /// Whether to warn about a program. The switch moves at once and back if it could not be saved.
    fn warn_about(&mut self, entry: String, on: bool) {
        self.error = None;
        if let Some(scan) = &mut self.scan {
            let findings = &mut Rc::make_mut(scan).findings;
            for f in findings.iter_mut().filter(|f| f.finding.entry_id == entry) {
                f.dont_ask = !on;
            }
        }
        let work = move |core: &crate::core::Core| {
            commands::set_dont_ask(&core.state, &entry, !on).map_err(|err| {
                let before = core.state.last_scan();
                (
                    err,
                    before.map(|r| conflict_actions::conflict_view(&core.state, &r)),
                )
            })
        };
        self.core.job("cc-settings", work, |app, saved| match saved {
            Ok(scan) => app.take_scan(scan),
            Err((err, before)) => {
                app.error = Some(err);
                if let Some(before) = before {
                    app.take_scan(before);
                }
            }
        });
    }
}

impl Programs {
    fn list(&mut self, app: &mut App, ui: &mut Ui, scan: &ConflictScan) {
        let Groups {
            interfering,
            running,
            others,
        } = app.groups(scan);
        if interfering.is_empty() {
            let text = "Nothing interferes with your devices.";
            ui.text_wrap(text, MD, theme::TEXT_MUTED);
        } else {
            let (one, now) = (interfering.len() == 1, interfering.iter().any(|f| f.interferes()));
            let text = match (one, now) {
                (true, true) => {
                    "This program lights the same devices. Colours flicker or get overwritten while it runs."
                }
                (false, true) => {
                    "These programs light the same devices. Colours flicker or get overwritten while they run."
                }
                (true, false) => "This program lights the same devices as soon as Windows starts it.",
                (false, false) => "These programs light the same devices as soon as Windows starts them.",
            };
            ui.text_wrap(text, MD, theme::TEXT_MUTED);
            self.group(app, ui, "Interfering", &interfering, true);
            ui.boxed(Style::col().gap(8.0), |ui| {
                let width = ui.size().0 - 2.0 * SIDE;
                let label = match (one, now, interfering.iter().any(|f| f.autostart_on)) {
                    _ if self.acting => "Closing…",
                    (true, true, true) => "Close it and keep it off",
                    (true, true, false) => "Close it",
                    (true, false, _) => "Keep it off",
                    (false, true, true) => "Close all and keep them off",
                    (false, true, false) => "Close all",
                    (false, false, _) => "Keep them off",
                };
                let close = Button::new(label).key(ui.id("close all")).primary().width(width);
                if close.disabled(self.acting).show(ui) {
                    let items: Vec<_> = interfering.iter().map(|f| item(f, f.autostart_on)).collect();
                    app.act(self, move |state| Ok(commands::resolve_conflicts(state, &items)));
                }
                let service = |t: &CloseTarget| matches!(t, CloseTarget::Service { .. });
                let prompts = |f: &&FindingView| f.close_targets.iter().any(service) || admin_autostart(f);
                if interfering.iter().any(prompts) {
                    ui.text_wrap("Windows asks for permission once.", SM, theme::TEXT_MUTED);
                }
                if self.by_itself && Button::new("Not now").ghost().width(width).show(ui) {
                    ui.command(Command::Close);
                }
            });
        }
        for (name, group) in [("Also running", running), ("Not running", others)] {
            if !group.is_empty() {
                ui.boxed(Style::col().gap(6.0).pads(0.0, 6.0, 0.0, 0.0), |ui| {
                    w::caption(ui, name);
                    self.group(app, ui, name, &group, false);
                });
            }
        }
    }

    fn group(&mut self, app: &mut App, ui: &mut Ui, name: &str, group: &[&FindingView], close: bool) {
        // the rows reach out a little, like the devices of the first view
        let style = Style::col().pads(-OUT, 0.0, -OUT, 0.0);
        ui.told(Id::NONE, style, Access::new(Role::List, name), |ui| {
            for f in group {
                self.row(app, ui, f, close);
            }
        });
    }

    /// A program: its name and what of ours it affects. A click shows the details.
    fn row(&mut self, app: &mut App, ui: &mut Ui, f: &FindingView, close: bool) {
        let entry = &f.finding.entry_id;
        let id = ui.id(entry);
        if ui.clicked(id) && !self.unfolded.remove(entry) {
            self.unfolded.insert(entry.clone());
        }
        let open = self.unfolded.contains(entry);
        let fill = if ui.hovered(id) {
            theme::ROW_HOVER
        } else {
            Color::CLEAR
        };
        let style = Style::row()
            .min_h(44.0)
            .gap(8.0)
            .pad2(OUT, 4.0)
            .radius(7.0)
            .bg(fill);
        let access = Access::new(Role::Button, f.finding.name.as_str()).expanded(open);
        ui.told(id, style.click().focus(), access, |ui| {
            ui.boxed(Style::col().fill().min_w(0.0), |ui| {
                ui.text_wrap(&f.finding.name, MD, theme::TEXT);
                let about = if close && !f.interferes() {
                    "Starts with Windows".to_owned()
                } else if only_a_driver(f) {
                    "Only its driver is loaded".to_owned()
                } else {
                    affected(app, f)
                };
                ui.text_wrap(&about, SM, theme::TEXT_MUTED);
            });
            if close && self.close_button(ui, f) {
                self.ask_to_close(f);
            }
            let icon = if open {
                &icons::CHEVRON_UP
            } else {
                &icons::CHEVRON_DOWN
            };
            ui.icon(icon, 14.0, theme::TEXT_MUTED);
        });
        if open {
            let style = Style::col().gap(12.0).pads(OUT, 4.0, OUT, 12.0);
            ui.named(id.with("details"), style, |ui| self.details(app, ui, f, !close));
        }
    }

    fn close_button(&self, ui: &mut Ui, f: &FindingView) -> bool {
        let button = Button::new("Close").key(ui.id("close")).small();
        !f.close_targets.is_empty() && button.disabled(self.acting).show(ui)
    }

    fn ask_to_close(&mut self, f: &FindingView) {
        let mut what: Vec<String> = Vec::new();
        for t in &f.close_targets {
            let name = match t {
                CloseTarget::Process { name, .. } => name.clone(),
                CloseTarget::Service { name } => format!("the service {name}"),
            };
            if !what.contains(&name) {
                what.push(name);
            }
        }
        let service = |t: &CloseTarget| matches!(t, CloseTarget::Service { .. });
        self.asking = Some(Asking {
            entry: f.finding.entry_id.clone(),
            name: f.finding.name.clone(),
            what,
            prompts: f.close_targets.iter().any(service) || admin_autostart(f),
            keep_off: f.autostart_on.then_some(true),
        });
    }

    fn question(&mut self, app: &mut App, ui: &mut Ui) {
        let Some(asking) = &mut self.asking else {
            return;
        };
        let title = format!("Close {}?", asking.name);
        let busy = self.acting;
        let body = |ui: &mut Ui| {
            let what: Vec<_> = asking.what.iter().map(String::as_str).collect();
            let mut text = format!("This ends {}. Unsaved work in it is lost.", list(&what));
            if asking.prompts {
                text += " Windows asks for permission.";
            }
            ui.text_wrap(&text, MD, theme::TEXT_MUTED);
            if let Some(keep) = &mut asking.keep_off
                && let Some(on) = w::option(ui, "keep off", "Keep it from starting with Windows", *keep, busy)
            {
                *keep = on;
            }
        };
        let (answer, dismissed) = w::dialog(ui, &title, Role::AlertDialog, busy, body, |ui| {
            let cancel = Button::new("Cancel").first().disabled(busy).show(ui);
            let label = if busy { "Closing…" } else { "Close" };
            (
                Button::new(label)
                    .key(ui.id("close it"))
                    .danger()
                    .disabled(busy)
                    .show(ui),
                cancel,
            )
        });
        match answer {
            Some((true, _)) => {
                let items = vec![ResolveItem {
                    entry_id: asking.entry.clone(),
                    close: true,
                    disable_autostart: asking.keep_off == Some(true),
                }];
                app.act(self, move |state| Ok(commands::resolve_conflicts(state, &items)));
            }
            Some((_, true)) => self.asking = None,
            _ if dismissed => self.asking = None,
            _ => {}
        }
    }

    /// What is known about a program, and what can be done about it.
    fn details(&mut self, app: &mut App, ui: &mut Ui, f: &FindingView, close: bool) {
        let finding = &f.finding;
        if !finding.note.is_empty() {
            ui.text_wrap(&finding.note, SM, theme::TEXT_MUTED);
        }
        let mut names = vec!["Vendor", "Controls", "Found"];
        if !finding.autostart.is_empty() {
            names.push("Starts with");
        }
        w::pairs(ui, SM, &names, |ui, i| match i {
            0 => ui.text_wrap(&finding.vendor, SM, theme::TEXT),
            1 => {
                let all = finding.affects.iter().any(|a| a == cc_conflicts::AFFECTS_ALL);
                let families: Vec<_> = finding.affects.iter().map(|a| family_label(a)).collect();
                let text = if all {
                    "All kinds of devices".to_owned()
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
        if f.autostart_on || f.can_reenable {
            let prompts = finding
                .autostart
                .iter()
                .any(|i| i.toggleable && i.needs_admin && i.enabled == f.autostart_on);
            let hint = if prompts {
                "Windows asks for permission."
            } else {
                ""
            };
            if let Some(on) = w::switch(ui, "Start with Windows", hint, f.autostart_on, self.acting) {
                let entry = finding.entry_id.clone();
                app.act(self, move |state| commands::set_autostart(state, &entry, on));
            }
        }
        if (finding.severity == Severity::High || finding.class == Class::Suite)
            && let Some(on) = w::switch(ui, "Warn about it", "", !f.dont_ask, false)
        {
            app.warn_about(finding.entry_id.clone(), on);
        }
        if close {
            ui.boxed(Style::row(), |ui| {
                if self.close_button(ui, f) {
                    self.ask_to_close(f);
                }
            });
        }
    }
}

fn item(f: &FindingView, keep_off: bool) -> ResolveItem {
    ResolveItem {
        entry_id: f.finding.entry_id.clone(),
        close: true,
        disable_autostart: keep_off,
    }
}

/// Whether keeping it from starting with Windows needs administrator rights.
fn admin_autostart(f: &FindingView) -> bool {
    f.finding
        .autostart
        .iter()
        .any(|i| i.can_turn_off() && i.needs_admin)
}

/// Whether nothing of it runs but a driver, which stays loaded until the next start of Windows.
fn only_a_driver(f: &FindingView) -> bool {
    let runs = |e: &Evidence| match e {
        Evidence::Service { state, .. } => *state == ServiceState::Running,
        Evidence::Process { .. } | Evidence::OpenRgbPort | Evidence::DynamicLighting(_) => true,
        Evidence::Driver { .. } | Evidence::Installed { .. } | Evidence::Path(_) => false,
    };
    f.finding.running && !f.finding.evidence.iter().any(runs)
}

/// The devices a program affects, by what the panel calls them.
fn affected(app: &App, f: &FindingView) -> String {
    let all = app.all_facts();
    let ours: Vec<_> = f
        .affected_devices
        .iter()
        .filter(|d| !app.is_hidden(&d.id))
        .map(|d| {
            let facts = all.iter().find(|f| f.id() == &d.id);
            facts.map_or_else(|| d.name.clone(), |f| f.name.clone())
        })
        .collect();
    let controlled = all.iter().filter(|f| !app.is_hidden(f.id())).count();
    match ours.as_slice() {
        [] => "None of your devices".to_owned(),
        all if all.len() > 1 && all.len() == controlled => "All devices".to_owned(),
        all => all.join(", "),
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
    fn what_interferes_is_apart_from_what_only_runs() {
        let mut app = super::super::tests::app();
        app.take_scan(conflict_actions::scan_and_keep(&app.core.state));
        let scan = app.scan.clone().expect("a scan");
        let groups = app.groups(&scan);
        let names =
            |all: &[&FindingView]| -> Vec<String> { all.iter().map(|f| f.finding.name.clone()).collect() };
        // about the two others the sample world does not want to be warned
        const G_HUB: &str = "Logitech G HUB / Logitech Gaming Software";
        assert_eq!(names(&groups.interfering), [G_HUB]);
        assert!(groups.running.iter().all(|f| f.finding.running));
        assert!(names(&groups.running).contains(&"SignalRGB".to_owned()));
        assert!(!groups.others.is_empty() && groups.others.iter().all(|f| !f.finding.running));
        let count = groups.interfering.len() + groups.running.len() + groups.others.len();
        assert_eq!(
            count,
            scan.findings.len(),
            "every finding is in exactly one group"
        );
        assert_eq!(app.interfering().expect("a hint").0, "1 program interferes");
        assert_eq!(affected(&app, groups.interfering[0]), "Mouse, Speakers");
        app.warn_about("signalrgb".to_owned(), true);
        assert_eq!(app.interfering().expect("a hint").0, "2 programs interfere");

        // closed, only a driver of it is left
        let items = ["signalrgb", "logitech_g_hub"].map(|entry| ResolveItem {
            entry_id: entry.to_owned(),
            close: true,
            disable_autostart: true,
        });
        let report = commands::resolve_conflicts(&app.core.state, &items);
        let outcome = Outcome::of(&report, app.scan.as_deref());
        assert_eq!(outcome.title, format!("Closed SignalRGB and {G_HUB}."));
        assert_eq!(outcome.lines, ["They no longer start with Windows."]);
        app.take_scan(report.scan);
        assert_eq!(app.interfering(), None);
        let scan = app.scan.clone().expect("a scan");
        let left = scan.findings.iter().filter(|f| only_a_driver(f));
        let left: Vec<_> = left.map(|f| f.finding.name.as_str()).collect();
        assert_eq!(left, ["SignalRGB"]);
    }

    #[test]
    fn a_step_that_failed_is_told_and_nothing_else() {
        let end = |name: &str, ok, unknown| {
            let action = Action::TerminateProcess {
                pid: 1,
                name: name.into(),
            };
            result(action, ok, unknown, None)
        };
        let report = |results| ActionReport {
            results,
            refused: Vec::new(),
            scan: ConflictScan::default(),
        };
        let none = Outcome::of(&report(Vec::new()), None);
        assert_eq!(
            (none.title.as_str(), none.lines.len()),
            ("Nothing needed to change.", 0)
        );
        let some = Outcome::of(
            &report(vec![end("a.exe", true, false), end("b.exe", false, false)]),
            None,
        );
        assert_eq!(some.lines, ["Could not end b.exe"]);
        let later = Outcome::of(&report(vec![end("a.exe", false, true)]), None);
        assert_eq!(later.lines, ["Not confirmed yet: end a.exe"]);
        assert_eq!(later.tone, Tone::Warning);
    }
}
