//! The start dialog (ADR 0001 #31): RGB suites that control one of the user's devices, and what to do about each.
//! Nothing happens until Proceed; Not now (also Escape) only stores the "Don't ask again" ticks. After Proceed the
//! dialog says what came of it.

use std::cell::Cell;

use cc_ui::style::Style;
use cc_ui::theme::{self, MD, SM};
use cc_ui::ui::{Role, Ui};
use cc_ui::widgets::{self as w, Button, Tone};

use super::App;
use super::conflicts::action_text;
use crate::commands;
use crate::conflict_actions::ActionReport;
use crate::conflicts::ConflictScan;
use crate::startup::{CloseTarget, ConflictProgram, ResolveItem, ResolveRequest};

/// A program and what is ticked for it.
#[derive(Debug)]
struct Choice {
    program: ConflictProgram,
    close: bool,
    autostart: bool,
    dont_ask: bool,
}

impl Choice {
    /// Whether what is ticked can show Windows' permission prompt.
    fn may_prompt(&self) -> bool {
        let service = |t: &CloseTarget| matches!(t, CloseTarget::Service { .. });
        self.close && self.program.close_targets.iter().any(service)
            || self.autostart && self.program.autostart.iter().any(|i| i.needs_admin)
    }
}

#[derive(Debug)]
enum Phase {
    Choose,
    /// The ticks are being saved.
    Saving,
    /// The programs are being closed.
    Closing,
    Done(ActionReport),
}

/// The dialog, with the programs as they were when it opened.
#[derive(Debug)]
pub struct StartDialog {
    choices: Vec<Choice>,
    phase: Phase,
    error: Option<String>,
}

impl StartDialog {
    /// A dialog about `programs`, with both ways to deal with each ticked.
    pub fn new(programs: &[ConflictProgram]) -> Self {
        let choice = |p: &ConflictProgram| Choice {
            close: !p.close_targets.is_empty(),
            autostart: !p.autostart.is_empty(),
            dont_ask: false,
            program: p.clone(),
        };
        Self {
            choices: programs.iter().map(choice).collect(),
            phase: Phase::Choose,
            error: None,
        }
    }

    fn name_of<'a>(&'a self, entry: &'a str) -> &'a str {
        let found = self.choices.iter().find(|c| c.program.entry_id == entry);
        found.map_or(entry, |c| &c.program.name)
    }
}

enum Answer {
    NotNow,
    Proceed,
    Done,
}

impl App {
    pub(super) fn start_dialog(&mut self, ui: &mut Ui) {
        let Some(dialog) = &mut self.start_dialog else {
            return;
        };
        let answer = dialog.show(ui);
        let Some(answer) = answer else {
            return;
        };
        let ticks: Vec<_> = (dialog.choices.iter())
            .filter(|c| c.dont_ask)
            .map(|c| c.program.entry_id.clone())
            .collect();
        match answer {
            Answer::Done => self.start_dialog = None,
            Answer::NotNow if ticks.is_empty() => self.start_dialog = None,
            Answer::NotNow => {
                dialog.phase = Phase::Saving;
                self.core.job(
                    "cc-settings",
                    move |core| save_ticks(&core.state, &ticks),
                    |app, saved| app.start_dialog_over(saved.map(|scan| (scan, None))),
                );
            }
            Answer::Proceed => {
                let items = dialog.choices.iter().filter(|c| c.close || c.autostart);
                let items: Vec<_> = items
                    .map(|c| ResolveItem {
                        entry_id: c.program.entry_id.clone(),
                        close: c.close,
                        disable_autostart: c.autostart,
                    })
                    .collect();
                dialog.phase = Phase::Closing;
                self.core.job(
                    "cc-action",
                    move |core| {
                        save_ticks(&core.state, &ticks)?;
                        let report = commands::resolve_conflicts(&core.state, &ResolveRequest { items })?;
                        Ok((Some(report.scan.clone()), Some(report)))
                    },
                    App::start_dialog_over,
                );
            }
        }
    }

    /// The dialog's work is done: it closes, or says what came of it.
    fn start_dialog_over(&mut self, done: Result<(Option<ConflictScan>, Option<ActionReport>), String>) {
        let Some(dialog) = &mut self.start_dialog else {
            return;
        };
        dialog.error = None;
        match done {
            Ok((scan, report)) => {
                match report {
                    Some(report) => dialog.phase = Phase::Done(report),
                    None => self.start_dialog = None,
                }
                if let Some(scan) = scan {
                    self.take_scan(scan);
                }
            }
            Err(err) => (dialog.phase, dialog.error) = (Phase::Choose, Some(err)),
        }
    }
}

/// Stores "Don't ask again" for `entries`. Returns the last scan with them, if there are any.
fn save_ticks(state: &crate::state::AppState, entries: &[String]) -> Result<Option<ConflictScan>, String> {
    let mut scan = None;
    for entry in entries {
        scan = Some(commands::set_dont_ask(state, entry, true)?);
    }
    Ok(scan)
}

impl StartDialog {
    fn show(&mut self, ui: &mut Ui) -> Option<Answer> {
        if matches!(self.phase, Phase::Done(_)) {
            return self.show_done(ui);
        }
        let busy = !matches!(self.phase, Phase::Choose);
        let closing = matches!(self.phase, Phase::Closing);
        let (choices, error) = (&mut self.choices, &self.error);
        let any = Cell::new(false);
        let body = |ui: &mut Ui| {
            ui.text_wrap(
                "These programs control the same devices as CaseControl, so colours flicker or get overwritten. \
                 CaseControl will close them and stop them from starting with Windows. You can turn autostart back \
                 on from the Conflicts page.",
                MD,
                theme::TEXT_MUTED,
            );
            for c in choices.iter_mut() {
                program(ui, c, busy);
            }
            any.set(choices.iter().any(|c| c.close || c.autostart));
            if choices.iter().any(Choice::may_prompt) {
                ui.text_wrap("Windows may ask for permission once.", SM, theme::TEXT_MUTED);
            }
            if let Some(error) = error {
                w::notice(ui, Tone::Error, error, &[]);
            }
        };
        let title = "Close other RGB programs?";
        let (answer, dismissed) = w::dialog(ui, title, Role::Dialog, busy, body, |ui| {
            let not_now = Button::new("Not now").first().disabled(busy).show(ui);
            let label = if closing { "Closing…" } else { "Proceed" };
            let proceed = Button::new(label).key(ui.id("proceed")).primary();
            (not_now, proceed.disabled(busy || !any.get()).show(ui))
        });
        match answer {
            Some((_, true)) => Some(Answer::Proceed),
            Some((true, _)) => Some(Answer::NotNow),
            _ => dismissed.then_some(Answer::NotNow),
        }
    }

    fn show_done(&mut self, ui: &mut Ui) -> Option<Answer> {
        let Phase::Done(report) = &self.phase else {
            return None;
        };
        let body = |ui: &mut Ui| {
            let failed = report.results.iter().any(|r| !r.ok && !r.unknown) || !report.refused.is_empty();
            let text = if failed {
                "Some steps did not work. The programs may still interfere with your devices."
            } else if report.results.iter().any(|r| r.unknown) {
                "Windows is still finishing some steps. The Conflicts page shows the result after a scan."
            } else {
                "Done. The programs are closed as chosen."
            };
            ui.text_wrap(text, MD, theme::TEXT_MUTED);
            let results = report
                .results
                .iter()
                .map(|r| (&r.entry_id, action_text(r), !r.ok && !r.unknown));
            let refused = report
                .refused
                .iter()
                .map(|r| (&r.entry_id, r.reason.clone(), true));
            ui.boxed(Style::col().gap(4.0).pads(20.0, 0.0, 0.0, 0.0), |ui| {
                for (i, (entry, text, bad)) in results.chain(refused).enumerate() {
                    let color = if bad { theme::DANGER } else { theme::TEXT_MUTED };
                    let line = format!("{}: {text}", self.name_of(entry));
                    ui.text_select(("result", i), &line, MD, color);
                }
            });
        };
        let (done, dismissed) = w::dialog(ui, "Other RGB programs", Role::Dialog, false, body, |ui| {
            Button::new("Done").primary().first().show(ui)
        });
        (done == Some(true) || dismissed).then_some(Answer::Done)
    }
}

/// A program: its name, which devices it is about, and what can be ticked.
fn program(ui: &mut Ui, c: &mut Choice, busy: bool) {
    let id = ui.id(("program", &c.program.entry_id));
    let style = Style::col()
        .gap(4.0)
        .pads(0.0, 12.0, 0.0, 0.0)
        .line_top(theme::BORDER);
    ui.named(id, style, |ui| {
        ui.text_wrap(&c.program.name, MD.bold(), theme::TEXT);
        let devices: Vec<_> = c
            .program
            .affected_devices
            .iter()
            .map(|d| d.name.as_str())
            .collect();
        ui.text_wrap(&format!("Controls {}", devices.join(", ")), SM, theme::TEXT_MUTED);
        ui.boxed(
            Style::row().wrap().gaps(20.0, 8.0).pads(0.0, 8.0, 0.0, 0.0),
            |ui| {
                let tick = |ui: &mut Ui, label: &str, on: &mut bool| {
                    if let Some(to) = w::option(ui, label, label, *on, busy) {
                        *on = to;
                    }
                };
                if c.program.close_targets.is_empty() {
                    ui.text("Not running", SM, theme::TEXT_MUTED);
                } else {
                    tick(ui, "Close now", &mut c.close);
                }
                if !c.program.autostart.is_empty() {
                    tick(ui, "Turn off autostart", &mut c.autostart);
                }
                tick(ui, "Don't ask again", &mut c.dont_ask);
            },
        );
    });
}
