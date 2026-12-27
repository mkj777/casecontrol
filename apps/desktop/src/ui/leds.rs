//! The LEDs of one device: which of them take the next colour, how many hang on a connector, and what else there is to
//! a device (ADR 0001 #19-#28, #41, #45, #50).
//!
//! Nothing selected means the whole device, which then behaves as in the first view. An effect shows one colour per
//! zone, so there whole zones are selected.

use cc_core::{DeviceId, Rgb};
use cc_ui::icons;
use cc_ui::style::{Align, Style};
use cc_ui::theme::{self, MD, SM};
use cc_ui::ui::{Place, Ui};
use cc_ui::widgets::{self as w, Button, Dimmer, IconButton, Slide};

use super::App;
use super::changes::Task;
use super::color::{Hsv, distinct};
use super::facts::{Facts, Grain, Look};
use super::home::{GAP, SIDE, foot};
use super::model::kind_label;
use super::parts::header;
use super::picker::Picked;
use super::preview::{Asked, Pick, Preview, Stroke};
use super::select::Selection;

/// The state of the view.
#[derive(Debug)]
pub struct Leds {
    id: DeviceId,
    selection: Selection,
    stroke: Option<Stroke>,
    /// The colours before the brightness of the selection was dragged, so that nothing is lost on the way.
    before: Option<Vec<Rgb>>,
}

impl Leds {
    pub fn new(id: DeviceId) -> Self {
        Self {
            id,
            selection: Selection::new(),
            stroke: None,
            before: None,
        }
    }

    /// The different colours of the selected LEDs.
    fn selected(&self, f: &Facts) -> Vec<Rgb> {
        let colors = f.seen.as_deref().unwrap_or(&f.colors);
        distinct(self.selection.iter().filter_map(|i| colors.get(*i).copied()))
    }

    fn paint(&self, app: &mut App, f: &Facts, picked: Picked) {
        let mut next = f.colors.clone();
        for i in &self.selection {
            let Some(now) = next.get_mut(*i) else {
                continue;
            };
            if f.fixed.contains(i) && !matches!(picked.color, Rgb::WHITE | Rgb::BLACK) {
                continue;
            }
            // another hue does not change how bright an LED is
            let level = now.intensity();
            *now = if picked.hue && level > 0 {
                Rgb::from(Hsv {
                    v: f32::from(level) / 255.0,
                    ..Hsv::from(picked.color)
                })
            } else {
                picked.color
            };
        }
        app.remember(picked.done);
        app.light_up(Some(f));
        if let Some(wish) = f.with(next) {
            app.ask(f.id(), wish);
        }
    }

    /// Makes the selected LEDs as bright as the bar says; they keep how bright they are to each other.
    fn dim(&mut self, app: &mut App, f: &Facts, slide: Slide) {
        let before = self.before.get_or_insert_with(|| f.colors.clone());
        let top =
            |all: &[Rgb], on: &Selection| on.iter().filter_map(|i| all.get(*i)).map(|c| c.intensity()).max();
        let top = top(before, &self.selection).unwrap_or(0);
        let mut next = before.clone();
        for i in &self.selection {
            let Some(c) = next.get_mut(*i) else {
                continue;
            };
            *c = if top == 0 {
                Rgb::white_level(slide.value as u8)
            } else {
                let k = slide.value / 100.0 * 255.0 / f32::from(top);
                let [r, g, b] = [c.r, c.g, c.b].map(|v| (f32::from(v) * k).round().min(255.0) as u8);
                Rgb::new(r, g, b)
            };
        }
        if slide.done {
            self.before = None;
        }
        app.remember(slide.done);
        if let Some(wish) = f.with(next) {
            app.ask(f.id(), wish);
        }
    }
}

impl App {
    pub(super) fn leds_page(&mut self, ui: &mut Ui) {
        let Some(mut page) = self.leds.take() else {
            return;
        };
        let all = self.all_facts();
        match all.iter().find(|f| f.id() == &page.id) {
            Some(f) => page.view(self, ui, f),
            None => {
                let style = Style::col().gap(GAP).pads(SIDE, SIDE, SIDE, SIDE);
                ui.boxed(style, |ui| {
                    header(self, ui, "Device not found", |_, _| {});
                    let text = "It is not connected any more, or its kind is switched off in the settings.";
                    ui.text_wrap(text, MD, theme::TEXT_MUTED);
                });
            }
        }
        self.leds = Some(page);
    }
}

impl Leds {
    fn view(&mut self, app: &mut App, ui: &mut Ui, f: &Facts) {
        let width = ui.size().0 - 2.0 * SIDE;
        let n = f.desc().led_count();
        let grain = f.grain();
        self.selection
            .retain(|i| *i < n && grain.is_some() && !f.dark.contains(i));

        ui.boxed(Style::col().rigid().gap(GAP).pads(SIDE, SIDE, SIDE, 0.0), |ui| {
            app.title_row(ui, Some(f), &[f], true);
            app.messages(ui);
        });
        let page = ui.id(("leds", app.visits));
        let middle = Style::col().fill().scroll().pads(SIDE, GAP, SIDE, 4.0);
        ui.named(page, middle, |ui| self.picture(app, ui, f, width, grain));
        let top = if grain.is_some() { 0.0 } else { GAP - 4.0 };
        ui.boxed(Style::col().rigid().gap(GAP).pads(SIDE, top, SIDE, GAP), |ui| {
            if let Some(grain) = grain {
                self.selection_line(ui, f, grain);
            }
            self.controls(app, ui, f, width);
        });
        self.actions(app, ui, f);
        app.device_dialogs(ui);
    }

    fn picture(&mut self, app: &mut App, ui: &mut Ui, f: &Facts, width: f32, grain: Option<Grain>) {
        let level = if f.look == Look::Own {
            1.0
        } else {
            f32::from(f.view.brightness) * f32::from(app.devices.lighting.master_brightness) / 10_000.0
        };
        let live = f.live(ui.now());
        if f.plays().is_some() && level > 0.0 {
            ui.wake_at(ui.now() + super::home::PICTURE);
        }
        let picture = Preview {
            desc: f.desc(),
            colors: live.as_deref(),
            by_zone: grain == Some(Grain::Zone),
            dark: &f.dark_zones,
            level,
            w: width,
            disabled: f.locked() || app.is_busy(f.id()),
        };
        let pick = Pick {
            selection: &mut self.selection,
            stroke: &mut self.stroke,
        };
        let before = pick.selection.clone();
        let asked = picture.show(ui, grain.map(|_| pick));
        if self.selection != before {
            ui.refresh();
        }
        let task = match asked {
            Some(Asked::On(zone, on)) => Task::ZoneOff(f.desc().zones[zone].name.clone(), !on),
            Some(Asked::Leds(zone, len)) => Task::Resize(zone, len),
            None => return,
        };
        app.start(f.id(), task);
    }

    /// How much is selected, and the way back to the whole device.
    fn selection_line(&mut self, ui: &mut Ui, f: &Facts, grain: Grain) {
        ui.boxed(Style::row().gap(8.0).h(theme::CONTROL_SM), |ui| {
            let desc = f.desc();
            let text = match (grain, self.selection.len()) {
                (Grain::Led, 0) => "Click or drag to pick single LEDs".to_owned(),
                (Grain::Led, some) => format!("{some} of {} LEDs", desc.led_count()),
                (Grain::Zone, 0) => "Click to pick single zones".to_owned(),
                (Grain::Zone, _) => {
                    let has = |z: &&cc_core::Zone| self.selection.contains(&z.start);
                    let all = desc.zones.iter().filter(|z| z.len > 0);
                    format!("{} of {} zones", all.clone().filter(has).count(), all.count())
                }
            };
            ui.boxed(Style::row().fill().min_w(0.0), |ui| {
                ui.text_cut(&text, SM.tabular(), theme::TEXT_MUTED);
            });
            if !self.selection.is_empty() && Button::new("Whole device").small().show(ui) {
                self.selection.clear();
                ui.refresh();
            }
        });
    }

    fn controls(&mut self, app: &mut App, ui: &mut Ui, f: &Facts, width: f32) {
        if self.selection.is_empty() {
            self.before = None;
            return app.color_controls(ui, width, Some(f), &[f]);
        }
        let colors = self.selected(f);
        let only_white = self.selection.is_subset(&f.fixed);
        if !f.only_fixed
            && let Some(picked) = app.picker.show(ui, width, &colors, only_white, false)
        {
            self.paint(app, f, picked);
        }
        let level = colors.iter().map(|c| c.level_percent()).max().unwrap_or(0);
        let bar = Dimmer {
            name: "Brightness of the selection",
            percent: level,
            w: width,
            disabled: false,
        };
        if let Some(slide) = bar.show(ui) {
            self.dim(app, f, slide);
        }
    }

    /// The bar at the bottom: what is needed rarely.
    fn actions(&mut self, app: &mut App, ui: &mut Ui, f: &Facts) {
        foot(ui, |ui| {
            let info = ui.id("Device info");
            let button = Button::new("Device info").key(info).ghost();
            if button.opens(ui.is_open(info), "Device info").show(ui) {
                ui.open(info, None, false);
            }
            device_info(ui, info, f);
            ui.spring();
            let more = ui.id("More");
            let button = IconButton::new("More", &icons::ELLIPSIS)
                .key(more)
                .size(36.0, 32.0);
            if button.expanded(ui.is_open(more)).tooltip(Align::End).show(ui) {
                ui.open(more, None, true);
            }
            if ui.is_open(more) {
                app.device_menu(ui, more, Place::Below(more, Align::End, 4.0), f, false);
            }
        });
    }
}

fn device_info(ui: &mut Ui, id: cc_ui::ui::Id, f: &Facts) {
    let info = &f.desc().info;
    w::popover(ui, id, "Device info", Align::Start, |ui| {
        let mut names = vec!["Name", "Kind", "Vendor", "Id", "Firmware", "LEDs"];
        names.retain(|n| *n != "Firmware" || info.firmware.is_some());
        w::pairs(ui, SM, &names, |ui, i| match names[i] {
            "Name" => ui.text_select("name", &info.name, SM, theme::TEXT),
            "Kind" => ui.text_wrap(&kind_label(info.kind), SM, theme::TEXT),
            "Vendor" => ui.text_wrap(&info.vendor, SM, theme::TEXT),
            "Id" => ui.text_select("id", info.id.as_str(), SM.mono(), theme::TEXT),
            "Firmware" => {
                let firmware = info.firmware.as_deref().unwrap_or_default();
                ui.text_select("firmware", firmware, SM.mono(), theme::TEXT);
            }
            _ => ui.text(&f.desc().led_count().to_string(), SM.tabular(), theme::TEXT),
        });
    });
}
