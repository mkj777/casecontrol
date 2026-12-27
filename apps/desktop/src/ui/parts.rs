//! What several views use: the line with the way back, and messages.

use cc_ui::icons;
use cc_ui::style::Style;
use cc_ui::theme::{self, SM};
use cc_ui::ui::Ui;
use cc_ui::widgets::{self as w, IconButton, Tone};

use super::{App, Page};

/// What a device that is left alone is dimmed to.
pub const DIMMED: f32 = 0.45;

/// The arrow back to the first view. It stands on the edge of the content, not its button.
pub fn back(app: &mut App, ui: &mut Ui) {
    ui.boxed(Style::row().rigid().pads(-6.0, 0.0, 0.0, 0.0), |ui| {
        if IconButton::new("Back", &icons::CHEVRON_LEFT).show(ui) {
            app.go = Some(Page::Home);
        }
    });
}

/// The title of a view with the way back, and what `f` adds at the right.
pub fn header(app: &mut App, ui: &mut Ui, title: &str, f: impl FnOnce(&mut App, &mut Ui)) {
    ui.boxed(Style::row().gap(4.0).min_h(theme::CONTROL_SM), |ui| {
        back(app, ui);
        w::title(ui, title);
        f(app, ui);
    });
}

/// A message whose lines can be copied.
pub fn notice(ui: &mut Ui, tone: Tone, title: &str, lines: &[String]) {
    w::notice_with(ui, tone, title, &[], |ui| {
        for (i, line) in lines.iter().enumerate() {
            ui.text_select(("line", i), line, SM, theme::TEXT_MUTED);
        }
    });
}

impl App {
    /// What went wrong and what is done, above what a view is about.
    pub(super) fn messages(&mut self, ui: &mut Ui) {
        if let Some(error) = &self.devices.engine_error {
            let what = "Restart CaseControl to try again. Details are in the log file.";
            w::notice(ui, Tone::Error, error, &[what]);
        }
        if let Some(error) = &self.error {
            w::notice(ui, Tone::Error, error, &[]);
        }
        if let Some(notice) = &self.notice {
            w::notice(ui, Tone::Info, notice, &[]);
        }
    }
}
