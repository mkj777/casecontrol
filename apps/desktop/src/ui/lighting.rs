//! The Lighting page: every device with what it shows, and what applies to all of them (ADR 0001 #41, #44).

use std::collections::BTreeSet;

use cc_core::{DeviceId, Rgb};
use cc_engine::DeviceView;
use cc_ui::geom::Color;
use cc_ui::icons;
use cc_ui::style::{Align, Justify, Style};
use cc_ui::theme::{self, ICON, LG, MD, RADIUS, SM};
use cc_ui::ui::{Access, Id, Place, Role, Ui};
use cc_ui::widgets::{self as w, Button, Entry, IconButton, Tone};

use super::model::{self, Status, family_label, kind_icon, lighting_label, shown_colors};
use super::parts::{self, DIMMED, brightness, hidden_title, status_icon};
use super::picker::{Picker, color_button};
use super::preview::Preview;
use super::{App, Page};
use crate::commands;

/// Room between two devices side by side; also the room inside a device's box.
const GAP: f32 = 16.0;
/// A device is at least this wide.
const NARROWEST: f32 = 280.0;
/// Below this width of the window the two halves of the toolbar stand below each other.
const WIDE_TOOLBAR: f32 = 964.0;

const FALLBACK_HELP: &str = "Take over all gives CaseControl control of every device. A device with nothing else selected shows this colour.";

/// The state of the page.
#[derive(Debug, Default)]
pub struct Lighting {
    /// What went wrong last.
    pub error: Option<String>,
    /// What went wrong with the fallback colour.
    color_error: Option<String>,
    /// Release all is running.
    releasing: bool,
    /// The brightness being set, until it is saved.
    brightness: Option<u8>,
    /// The fallback colour being picked, until it is saved.
    fallback: Option<Rgb>,
    picker: Picker,
}

impl Lighting {
    /// The page is opened: what went wrong before is over.
    pub fn open(&mut self) {
        (self.error, self.color_error) = (None, None);
        self.picker = Picker::default();
    }
}

impl App {
    pub(super) fn lighting_page(&mut self, ui: &mut Ui, width: f32) {
        hidden_title(ui, "Lighting");
        self.toolbar(ui, width);
        ui.space(0.0, 40.0);
        let list = self.devices.clone();
        let engine_error = list.engine_error.as_deref().unwrap_or_default();
        let messages: Vec<_> = (list.engine_error.is_some())
            .then_some((
                Tone::Error,
                engine_error,
                &["Restart CaseControl to try again. Details are in the log file."][..],
            ))
            .into_iter()
            .chain(parts::error(&self.lighting.error))
            .chain(parts::error(&self.lighting.color_error))
            .collect();
        parts::messages(ui, &messages);

        let shown: Vec<_> = list
            .devices
            .iter()
            .map(|d| (d, self.is_hidden(&d.description.info.id)))
            .filter(|(_, hidden)| self.show_hidden_devices || !hidden)
            .collect();
        if !shown.is_empty() {
            self.grid(ui, width, &shown);
        } else if !list.devices.is_empty() {
            w::empty_state(ui, "All devices are hidden", |ui| {
                let text = "Turn on Show hidden to see them. Right-click a device to unhide it.";
                ui.text_wrap(text, MD, theme::TEXT_MUTED);
            });
        } else if !self.found {
            self.looking(ui);
        } else if list.engine_error.is_none() {
            self.no_devices(ui);
        }
        if !list.failures.is_empty() {
            ui.space(0.0, 56.0);
            w::heading(ui, "Found but not started");
            ui.space(0.0, 16.0);
            ui.told(
                Id::NONE,
                Style::col(),
                Access::new(Role::List, "Found but not started"),
                |ui| {
                    for (i, f) in list.failures.iter().enumerate() {
                        w::list_row(ui, i == 0, family_label(&f.family), |ui| {
                            ui.text_select(("why", i), &model::error_label(&f.error), MD, theme::TEXT_MUTED);
                        });
                    }
                },
            );
        }
    }

    /// Profiles, takeover, hidden devices and rescan on the left; brightness and the fallback colour on the right.
    fn toolbar(&mut self, ui: &mut Ui, width: f32) {
        let narrow = ui.size().0 < WIDE_TOOLBAR;
        let bar = Style::row().wrap().gaps(24.0, 16.0).justify(Justify::Between);
        ui.boxed(bar, |ui| {
            let left = Style::row().gap(16.0);
            let left = if narrow {
                left.w(width).wrap()
            } else {
                left.rigid()
            };
            let busy = self.scanning || !self.found;
            let down = self.core.state.engine().is_err();
            ui.boxed(left, |ui| {
                self.profile_menu(ui, busy);
                self.takeover(ui, busy || down);
                ui.boxed(Style::row().gap(4.0).rigid(), |ui| {
                    let eye = if self.show_hidden_devices {
                        &icons::EYE
                    } else {
                        &icons::EYE_OFF
                    };
                    let hidden = IconButton::new("Show hidden", eye)
                        .pressed(self.show_hidden_devices)
                        .disabled(self.scanning)
                        .tooltip(Align::Start);
                    if hidden.show(ui) {
                        self.show_hidden_devices = !self.show_hidden_devices;
                    }
                    let name = if self.scanning { "Scanning…" } else { "Rescan" };
                    let rescan = IconButton::new(name, &icons::REFRESH_CW)
                        .key(ui.id("rescan"))
                        .disabled(busy)
                        .tooltip(Align::Start);
                    if rescan.show(ui) {
                        self.rescan();
                    }
                });
            });
            let right = Style::row().fill().gap(16.0).justify(Justify::End);
            ui.boxed(right, |ui| {
                self.master_brightness(ui, busy || down || self.lighting.releasing);
                self.fallback_color(ui);
                IconButton::new("Help", &icons::CIRCLE_QUESTION_MARK)
                    .help(FALLBACK_HELP, Align::End)
                    .show(ui);
            });
        });
    }

    /// One button: takes over what can be taken over, else releases what is driven (ADR 0001 #41).
    fn takeover(&mut self, ui: &mut Ui, off: bool) {
        const LABELS: [&str; 3] = ["Take over all", "Release all", "Releasing…"];
        let list = self.devices.clone();
        let of = |d: &DeviceView, s: Status| Status::of(d) == s;
        let take = list.devices.iter().any(|d| {
            of(d, Status::Released) && d.takeover.is_some() && !self.is_hidden(&d.description.info.id)
        });
        let any = list.devices.iter().any(|d| of(d, Status::Active));
        let releasing = self.lighting.releasing;
        let (label, icon) = match (releasing, take) {
            (true, _) => (LABELS[2], &icons::POWER_OFF),
            (_, true) => (LABELS[0], &icons::POWER),
            _ => (LABELS[1], &icons::POWER_OFF),
        };
        // as wide as the longest label, so that nothing moves
        let widest = LABELS.iter().map(|l| ui.measure(l, MD)).fold(0.0, f32::max);
        let button = Button::new(label)
            .key(ui.id("takeover"))
            .icon(icon)
            .width(widest + ICON + 8.0 + 2.0 * (16.0 + ui.hair(1.0)))
            .disabled(off || releasing || (!take && !any));
        if !button.show(ui) {
            return;
        }
        self.lighting.error = None;
        if take {
            self.lighting.error = commands::take_over_all(&self.core.state).err();
            self.read_devices();
            return;
        }
        self.lighting.releasing = true;
        self.core.job(
            "cc-release",
            |core| commands::release_all(&core.state),
            |app, done| {
                app.lighting.releasing = false;
                match done {
                    Ok(report) => {
                        match report.released {
                            0 => {}
                            1 => app.say("1 device released"),
                            n => app.say(&format!("{n} devices released")),
                        }
                        let failed: Vec<_> = report
                            .failed
                            .iter()
                            .map(|f| format!("{}: {}", app.name_of(&f.id), f.error))
                            .collect();
                        app.lighting.error = (!failed.is_empty())
                            .then(|| format!("Some devices could not be released. {}", failed.join("; ")));
                    }
                    Err(err) => app.lighting.error = Some(err),
                }
                app.read_devices();
            },
        );
    }

    fn master_brightness(&mut self, ui: &mut Ui, off: bool) {
        let now = self
            .lighting
            .brightness
            .unwrap_or(self.devices.lighting.master_brightness);
        let Some(slide) = brightness(ui, "All brightness", now, "", off) else {
            return;
        };
        let percent = slide.value as u8;
        self.lighting.brightness = Some(percent);
        if let Err(err) = commands::set_master_brightness(&self.core.state, percent) {
            self.lighting.brightness = None;
            self.lighting.error = Some(err);
        } else if slide.done {
            self.core.job(
                "cc-settings",
                move |core| commands::save_master_brightness(&core.state, percent),
                |app, saved| {
                    app.lighting.brightness = None;
                    if saved.is_err() {
                        app.lighting.error = saved.err();
                    }
                    app.read_devices();
                },
            );
        }
        self.read_devices();
    }

    /// The colour a takeover shows on devices that nothing else is known for (ADR 0001 #37).
    fn fallback_color(&mut self, ui: &mut Ui) {
        let state = &self.core.state;
        let now = self.lighting.fallback.unwrap_or(state.settings().default_color);
        let off = self.scanning || state.settings_error().is_some();
        let Some(picked) = color_button(ui, &mut self.lighting.picker, "Fallback colour", now, off) else {
            return;
        };
        self.lighting.color_error = None;
        self.lighting.fallback = Some(picked.color);
        commands::set_default_color(state, picked.color);
        if picked.done {
            self.core.job(
                "cc-settings",
                move |core| commands::save_default_color(&core.state, picked.color),
                |app, saved| {
                    app.lighting.fallback = None;
                    app.lighting.color_error = saved.err();
                },
            );
        }
    }

    /// Looks for devices again. The page is out of order meanwhile.
    pub(super) fn rescan(&mut self) {
        if self.scanning || !self.found {
            return;
        }
        self.scanning = true;
        self.core.job(
            "cc-rescan",
            |core| commands::rescan(&core.state),
            |app, ()| {
                app.scanning = false;
                app.read_devices();
            },
        );
    }

    /// The devices in up to three columns that fill the width. Pictures and names line up with the toolbar; only the
    /// tint under the pointer reaches out.
    fn grid(&mut self, ui: &mut Ui, width: f32, shown: &[(&DeviceView, bool)]) {
        let width = width + 2.0 * GAP;
        let least = NARROWEST.max((width - 2.0 * GAP) / 3.0);
        let columns = (((width + GAP) / (least + GAP)) as usize).max(1);
        let w = (width - (columns - 1) as f32 * GAP) / columns as f32;
        let mut style = Style::col().gap(24.0).pads(-GAP, -GAP, -GAP, 0.0);
        if self.scanning {
            style = style.fade(0.5).inert();
        }
        ui.told(Id::NONE, style, Access::new(Role::List, "Devices"), |ui| {
            for row in shown.chunks(columns) {
                ui.boxed(Style::row().align(Align::Stretch).gap(GAP), |ui| {
                    for (view, hidden) in row {
                        self.device(ui, view, *hidden, w);
                    }
                });
            }
        });
    }

    /// A device: its picture, its name and status, and what it shows. All of it opens the device.
    fn device(&mut self, ui: &mut Ui, view: &DeviceView, hidden: bool, w: f32) {
        let (desc, info) = (&*view.description, &view.description.info);
        let id = ui.id(("device", &info.id));
        let menu = id.with("menu");
        if !hidden && ui.clicked(id) {
            self.go = Some(Page::Device(info.id.clone()));
        }
        if let Some(at) = ui.menu_asked(id) {
            ui.open(menu, Some(at), true);
        }
        let status = if hidden { Status::Hidden } else { Status::of(view) };
        let line = lighting_label(view).filter(|_| !hidden).unwrap_or_default();
        let mut style = Style::col()
            .w(w)
            .gap(16.0)
            .pad(GAP)
            .radius(RADIUS[2])
            .focus()
            .menu();
        if !hidden {
            let hover = ui.hovered(id);
            style = style
                .click()
                .bg(if hover { theme::SURFACE } else { Color::CLEAR });
        }
        let access = Access::new(Role::Link, info.name.as_str())
            .value(format!("{} {line}", status.word()).trim())
            .disabled(hidden);
        let fade = if hidden { DIMMED } else { 1.0 };
        let dark = self.devices.hidden.get(&info.id).map(|h| h.zones.as_slice());
        let dark: BTreeSet<usize> = model::zones_named(desc, dark.unwrap_or_default());
        ui.told(id, style, access, |ui| {
            let lights = Style::col().grow().min_h(96.0).justify(Justify::End).fade(fade);
            ui.boxed(lights, |ui| {
                Preview {
                    desc,
                    colors: shown_colors(view),
                    hidden: &dark,
                    intensity: 1.0,
                    w: w - 2.0 * GAP,
                }
                .small(ui);
            });
            ui.boxed(Style::col(), |ui| {
                ui.boxed(Style::row().gap(8.0), |ui| {
                    ui.boxed(Style::row().min_w(0.0).gap(8.0).fade(fade), |ui| {
                        ui.icon(kind_icon(info.kind), ICON, theme::TEXT_MUTED);
                        ui.text_cut(&info.name, MD.bold(), theme::TEXT);
                    });
                    status_icon(ui, "device", status);
                });
                ui.boxed(Style::row().h(SM.line()), |ui| {
                    ui.text_cut(line, SM, theme::TEXT_MUTED);
                });
            });
        });
        let label = if hidden { "Unhide device" } else { "Hide device" };
        let place = Place::Below(id, Align::Start, 0.0);
        if w::menu(ui, menu, &info.name, place, 0.0, &[Entry::new(label)]).is_some() {
            // only letting go of a driven device needs to be said: the rest is seen
            let releases = !hidden && status == Status::Active;
            self.hide(info.id.clone(), !hidden, releases);
        }
    }

    fn hide(&mut self, id: DeviceId, hidden: bool, releases: bool) {
        self.lighting.error = None;
        self.core.job(
            "cc-hide",
            move |core| commands::set_device_hidden(&core.state, &id, hidden),
            move |app, done| {
                if done.is_ok() && releases {
                    app.say("Device released");
                }
                app.lighting.error = done.err();
                app.read_devices();
            },
        );
    }

    fn no_devices(&mut self, ui: &mut Ui) {
        w::empty_state(ui, "No devices detected", |ui| {
            let text = "Other RGB software can hold a device so CaseControl cannot reach it. Close it and rescan, \
                        or see Conflicts for what is running.";
            if w::text_with_link(ui, text, "Conflicts", MD, theme::TEXT_MUTED) {
                self.go = Some(Page::Conflicts);
            }
            let label = if self.scanning { "Scanning…" } else { "Rescan" };
            let rescan = Button::new(label).key(ui.id("rescan now")).primary();
            if rescan.disabled(self.scanning).show(ui) {
                self.rescan();
            }
        });
    }

    /// Shown while the first look for devices takes long enough to notice.
    fn looking(&mut self, ui: &mut Ui) {
        const PATIENCE: std::time::Duration = std::time::Duration::from_millis(300);
        let since = self.since + PATIENCE;
        if ui.now() < since {
            ui.wake_at(since);
        } else {
            ui.text("Looking for devices…", LG, theme::TEXT_MUTED);
        }
    }
}
