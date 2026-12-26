//! What several pages use: status icons, labelled sliders and fields, messages.

use std::hash::Hash;

use cc_ui::icon::Icon;
use cc_ui::style::{Align, Style};
use cc_ui::text::Wrap;
use cc_ui::theme::{self, ICON, MD, SM};
use cc_ui::ui::{Access, Id, Role, Ui};
use cc_ui::widgets::{self as w, Slide, Slider, Tone};

use super::model::Status;

/// What a hidden thing that is shown anyway is dimmed to.
pub const DIMMED: f32 = 0.45;

/// An icon whose name is its tooltip.
fn named_icon(ui: &mut Ui, id: Id, icon: &'static Icon, name: &str, color: cc_ui::geom::Color) {
    ui.told(
        id,
        Style::row().rigid().hit(),
        Access::new(Role::Image, name),
        |ui| {
            ui.icon(icon, ICON, color);
        },
    );
    ui.tooltip(id, name, Align::Start);
}

/// The status of a device or zone.
pub fn status_icon(ui: &mut Ui, key: impl Hash, status: Status) {
    let id = ui.id(("status", key));
    let (icon, color) = status.icon();
    named_icon(ui, id, icon, status.word(), color);
}

/// An icon in place of a label.
pub fn icon_label(ui: &mut Ui, icon: &'static Icon, name: &str) {
    let id = ui.id(("label", name));
    named_icon(ui, id, icon, name, theme::TEXT_MUTED);
}

/// A brightness in a toolbar: an icon, a slider that gives way when the row is tight, and the percentage. `hint`
/// hangs below it.
pub fn brightness(ui: &mut Ui, name: &str, percent: u8, hint: &str, disabled: bool) -> Option<Slide> {
    let font = MD.tabular();
    let readout = ui.measure("100 %", font);
    let style = Style::row()
        .gap(12.0)
        .grow()
        .max_w(ICON + 12.0 + 200.0 + 12.0 + readout);
    ui.boxed(style, |ui| {
        icon_label(ui, &cc_ui::icons::SUN, name);
        let slide = Slider {
            name,
            value: percent.into(),
            min: 0.0,
            max: 100.0,
            step: 1.0,
            disabled,
        }
        .show(ui, Style::row().grow().min_w(80.0).max_w(200.0));
        let shown = slide.map_or(percent, |s| s.value as u8);
        let value = format!("{shown} %");
        let place = Style::row().w(readout).rigid();
        ui.text_in(Id::NONE, place, &value, font, Wrap::No, theme::TEXT_MUTED);
        if !hint.is_empty() {
            let width = ui.measure(hint, SM);
            ui.boxed(Style::col().cover().align(Align::End), |ui| {
                ui.space(0.0, font.line());
                let all_of_it = Style::row().min_w(width);
                ui.text_in(Id::NONE, all_of_it, hint, SM, Wrap::No, theme::TEXT_MUTED);
            });
        }
        slide
    })
}

/// A label above a control, with a readout to the right of the control unless `value` is empty.
pub fn field<R>(ui: &mut Ui, label: &str, value: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.boxed(Style::col().gap(8.0), |ui| {
        ui.text_cut(label, MD, theme::TEXT_MUTED);
        ui.boxed(Style::row().gap(16.0).min_h(MD.line()), |ui| {
            let out = ui.boxed(Style::row().fill().min_w(0.0).gap(12.0), f);
            if !value.is_empty() {
                ui.boxed(Style::row().w(48.0).rigid(), |ui| {
                    ui.spring();
                    ui.text(value, MD.tabular(), theme::TEXT_MUTED);
                });
            }
            out
        })
    })
}

/// A [`field`] with a slider over whole numbers.
pub fn slider_field(
    ui: &mut Ui,
    label: &str,
    value: u32,
    (min, max): (u32, u32),
    unit: &str,
    disabled: bool,
) -> Option<Slide> {
    let readout = format!("{value}{unit}");
    field(ui, label, &readout, |ui| {
        Slider {
            name: label,
            value: value as f32,
            min: min as f32,
            max: max as f32,
            step: 1.0,
            disabled,
        }
        .show(ui, Style::row().grow())
    })
}

/// The title of a page that the sidebar already names: only for screen readers.
pub fn hidden_title(ui: &mut Ui, name: &str) {
    let access = Access::new(Role::Heading, name).level(1);
    ui.told(Id::NONE, Style::row(), access, |_| {});
}

/// A message on a page: its tone, the first line, and smaller lines below it.
pub type Message<'a> = (Tone, &'a str, &'a [&'a str]);

/// The messages above a page's content, with room below them if there are any.
pub fn messages(ui: &mut Ui, all: &[Message<'_>]) {
    if all.is_empty() {
        return;
    }
    ui.boxed(Style::col().gap(12.0).pads(0.0, 0.0, 0.0, 24.0), |ui| {
        for (tone, text, details) in all {
            w::notice(ui, *tone, text, details);
        }
    });
}

/// The error in `error`, if there is one.
pub fn error(error: &Option<String>) -> Option<Message<'_>> {
    Some((Tone::Error, error.as_deref()?, &[]))
}
