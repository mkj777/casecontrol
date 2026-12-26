//! The picture of a device's LEDs in their current colours: a key grid, rows of dots, or one large lamp for a zone
//! that lights as one. Small on the Lighting page; large on the device page, with zone names, where LEDs are selected
//! (ADR 0001 #22, #28, #45).
//!
//! Without colours (a device that shows its own light and cannot say which) the lamps are empty outlines, never
//! made-up colours. Zones that are only white are drawn white at the level of their colour times the brightness.

use std::collections::BTreeSet;
use std::ops::Range;

use cc_core::{DeviceDescription, Rgb, Zone, ZoneKind};
use cc_ui::geom::{Color, Rect};
use cc_ui::style::{Cursor, Style};
use cc_ui::theme::{self, ROUND, SM};
use cc_ui::ui::{Access, Draw, Id, Phase, Role, Ui};

use super::color::paint;
use super::model::{self, Status};
use super::parts::{DIMMED, status_icon};
use super::select::{self, Selection, Sweep};

/// Sizes of one of the two pictures, in logical pixels.
struct Look {
    dot: (f32, f32),
    dot_gap: f32,
    key: f32,
    key_gap: f32,
    key_radius: f32,
    zone_gap: f32,
    centred: bool,
}

const SMALL: Look = Look {
    dot: (12.0, 20.0),
    dot_gap: 4.0,
    key: 28.0,
    key_gap: 2.0,
    // larger corners would turn small keys into dots
    key_radius: 3.0,
    zone_gap: 12.0,
    centred: false,
};

const LARGE: Look = Look {
    dot: (14.0, 28.0),
    dot_gap: 8.0,
    key: 56.0,
    key_gap: 4.0,
    key_radius: 6.0,
    zone_gap: 24.0,
    centred: true,
};

/// The LEDs drawn as one shape, and where in the zone.
#[derive(Debug, Clone, PartialEq)]
struct Lamp {
    leds: Range<usize>,
    at: Rect,
}

/// A zone laid out for a width.
#[derive(Debug, Default)]
struct Lamps {
    all: Vec<Lamp>,
    radius: f32,
    h: f32,
}

impl Lamps {
    fn at(&self, x: f32, y: f32) -> Option<&Lamp> {
        self.all.iter().find(|l| l.at.contains(x, y))
    }
}

impl Look {
    /// Places the lamps of `zone` in the width `w`. `alone`: the device has no other zone. All lamps of a zone get the
    /// same number of device pixels, and so do the gaps, so that none looks different from its neighbour.
    fn lay_out(&self, desc: &DeviceDescription, zone: &Zone, w: f32, alone: bool, scale: f32) -> Lamps {
        let leds = model::leds(desc, zone);
        let px = |v: f32| (v * scale + 0.01).floor();
        let room = px(w);
        let left = |used: f32| {
            if self.centred {
                ((room - used) / 2.0).floor().max(0.0)
            } else {
                0.0
            }
        };
        let lamp = |leds: Range<usize>, x: f32, y: f32, w: f32, h: f32| Lamp {
            leds,
            at: Rect::new(x / scale, y / scale, w / scale, h / scale),
        };
        match &zone.kind {
            ZoneKind::Matrix { width, map, .. } => {
                let n = (*width as usize).max(1);
                let gap = px(self.key_gap);
                let gaps = gap * (n - 1) as f32;
                let side = ((room.min(px(n as f32 * self.key)) - gaps) / n as f32)
                    .floor()
                    .max(1.0);
                let x0 = left(side * n as f32 + gaps);
                let place = |(i, led): (usize, &Option<u32>)| {
                    let led = leds.start + led.map(|l| l as usize)?;
                    let (x, y) = ((i % n) as f32 * (side + gap), (i / n) as f32 * (side + gap));
                    leds.contains(&led)
                        .then(|| lamp(led..led + 1, x0 + x, y, side, side))
                };
                let rows = map.len().div_ceil(n) as f32;
                Lamps {
                    all: map.iter().enumerate().filter_map(place).collect(),
                    radius: self.key_radius,
                    h: (rows * (side + gap) - gap).max(0.0) / scale,
                }
            }
            ZoneKind::Single => {
                let (w, radius) = match (self.centred, alone) {
                    (true, _) => ((0.24 * w).clamp(96.0, 160.0), theme::RADIUS[1]),
                    (false, true) => (w.min(192.0), theme::RADIUS[1]),
                    (false, false) => (64.0, theme::RADIUS[0]),
                };
                let (w, h) = (px(w), px(w / 2.0));
                Lamps {
                    all: vec![lamp(leds, left(w), 0.0, w, h)],
                    radius,
                    h: h / scale,
                }
            }
            ZoneKind::Linear => {
                let n = leds.len();
                let gap = px(self.dot_gap);
                let share = (room - n.saturating_sub(1) as f32 * gap) / n.max(1) as f32;
                let dot = share.floor().clamp(px(self.dot.0), px(self.dot.1));
                let in_row = (((room + gap) / (dot + gap)).floor() as usize).max(1);
                let place = |i: usize| {
                    let (row, col) = (i / in_row, i % in_row);
                    let there = (n - row * in_row).min(in_row) as f32;
                    let x = left(there * (dot + gap) - gap) + col as f32 * (dot + gap);
                    let led = leds.start + i;
                    lamp(led..led + 1, x, row as f32 * (dot + gap), dot, dot)
                };
                let rows = n.div_ceil(in_row) as f32;
                Lamps {
                    all: (0..n).map(place).collect(),
                    radius: ROUND,
                    h: (rows * (dot + gap) - gap).max(0.0) / scale,
                }
            }
        }
    }
}

/// A drag over the LEDs.
#[derive(Debug, Clone, Copy)]
pub struct Stroke {
    sweep: Sweep,
    /// Where the pointer was, in the window.
    at: (f32, f32),
}

/// Selecting LEDs in the large picture.
#[derive(Debug)]
pub struct Pick<'a> {
    pub selection: &'a mut Selection,
    pub stroke: &'a mut Option<Stroke>,
}

/// What a picture shows.
#[derive(Debug)]
pub struct Preview<'a> {
    pub desc: &'a DeviceDescription,
    /// One colour per LED, if it is known what the device shows.
    pub colors: Option<&'a [Rgb]>,
    /// The hidden zones.
    pub hidden: &'a BTreeSet<usize>,
    /// How bright zones that are only white are, from 0 to 1.
    pub intensity: f32,
    /// Width of the picture.
    pub w: f32,
}

impl Preview<'_> {
    /// The small picture, without the hidden zones.
    pub fn small(&self, ui: &mut Ui) {
        let zones = self.desc.zones.iter().enumerate();
        let shown: Vec<_> = zones.filter(|(i, _)| !self.hidden.contains(i)).collect();
        ui.boxed(Style::col().gap(SMALL.zone_gap), |ui| {
            for (_, zone) in &shown {
                let lamps = SMALL.lay_out(self.desc, zone, self.w, shown.len() == 1, ui.scale());
                if lamps.all.is_empty() {
                    no_leds(ui, zone);
                    continue;
                }
                let shapes = self.shapes(zone, &lamps, None, None);
                ui.draw(Id::NONE, Style::row().h(lamps.h), None, shapes);
            }
        });
    }

    /// The large picture. Returns the zone whose menu was asked for and where.
    pub fn large(
        &self,
        ui: &mut Ui,
        show_hidden: bool,
        mut pick: Option<Pick<'_>>,
    ) -> Option<(usize, (f32, f32))> {
        struct Shown<'z> {
            index: usize,
            zone: &'z Zone,
            hidden: bool,
            id: Id,
            lamps: Lamps,
        }
        let mut zones = Vec::new();
        for (index, zone) in self.desc.zones.iter().enumerate() {
            let hidden = self.hidden.contains(&index);
            if !hidden || show_hidden {
                zones.push(Shown {
                    index,
                    zone,
                    hidden,
                    id: ui.id(("zone", index)),
                    lamps: LARGE.lay_out(self.desc, zone, self.w, false, ui.scale()),
                });
            }
        }
        if let Some(pick) = &mut pick {
            // LEDs at a point in the window
            let find = |ui: &Ui, (x, y): (f32, f32)| {
                zones.iter().filter(|z| !z.hidden).find_map(|z| {
                    let r = ui.rect(z.id.with("lamps"))?;
                    z.lamps
                        .at(x - r.x, y - r.y)
                        .map(|l| l.leds.clone())
                        .filter(|l| !l.is_empty())
                })
            };
            for z in zones.iter().filter(|z| !z.hidden) {
                let lamps = z.id.with("lamps");
                let Some(d) = ui.drag(lamps) else {
                    continue;
                };
                let r = ui.rect(lamps).unwrap_or_default();
                let to = (r.x + d.x, r.y + d.y);
                if d.phase == Phase::Start {
                    *pick.stroke = find(ui, to).map(|leds| Stroke {
                        sweep: select::begin(pick.selection, leds, d.mods.ctrl),
                        at: to,
                    });
                } else if let Some(stroke) = pick.stroke {
                    // a quick pointer jumps: take what lies between
                    let (dx, dy) = (to.0 - stroke.at.0, to.1 - stroke.at.1);
                    let steps = (dx.hypot(dy) / 4.0).ceil().max(1.0);
                    for i in 1..=steps as usize {
                        let t = i as f32 / steps;
                        if let Some(leds) = find(ui, (stroke.at.0 + dx * t, stroke.at.1 + dy * t)) {
                            select::sweep_over(pick.selection, leds, stroke.sweep);
                        }
                    }
                    stroke.at = to;
                }
                if d.phase == Phase::End {
                    *pick.stroke = None;
                }
            }
        }
        let mut menu = None;
        ui.boxed(Style::col().gap(LARGE.zone_gap), |ui| {
            for z in &zones {
                if let Some(at) = ui.menu_asked(z.id) {
                    menu = Some((z.index, at));
                }
                let access = Access::new(Role::Group, z.zone.name.as_str());
                // keys stand close to each other and to their name
                let gap = if matches!(z.zone.kind, ZoneKind::Matrix { .. }) {
                    LARGE.key_gap
                } else {
                    LARGE.dot_gap
                };
                ui.told(z.id, Style::col().gap(gap).hit().menu(), access, |ui| {
                    let mut pick = pick.as_mut().filter(|_| !z.hidden);
                    self.head(ui, z.zone, z.hidden, pick.as_mut().map(|p| &mut *p.selection));
                    let selection = pick.map(|p| &*p.selection);
                    self.lamps(ui, z.id.with("lamps"), z.zone, &z.lamps, z.hidden, selection);
                });
            }
        });
        menu
    }

    /// The name above a zone. While LEDs can be selected it selects all of the zone.
    fn head(&self, ui: &mut Ui, zone: &Zone, hidden: bool, selection: Option<&mut Selection>) {
        ui.boxed(Style::row().center().gap(12.0).min_h(theme::CONTROL_SM), |ui| {
            let Some(selection) = selection else {
                let fade = if hidden { DIMMED } else { 1.0 };
                ui.boxed(Style::row().min_w(0.0).fade(fade), |ui| {
                    ui.text_cut(&zone.name, SM, theme::TEXT_MUTED);
                });
                if hidden {
                    status_icon(ui, "zone", Status::Hidden);
                }
                return;
            };
            let id = ui.id("name");
            if ui.clicked(id) {
                let ctrl = ui.mods().ctrl;
                select::zone(selection, model::leds(self.desc, zone), ctrl);
            }
            let color = if ui.hovered(id) {
                theme::TEXT
            } else {
                theme::TEXT_MUTED
            };
            let style = Style::row()
                .h(theme::CONTROL_SM)
                .pad2(12.0, 0.0)
                .min_w(0.0)
                .radius(theme::RADIUS[1])
                .hit()
                .click()
                .focus();
            let name = format!("Select {} (Ctrl-click to add)", zone.name);
            ui.told(id, style, Access::new(Role::Button, name.as_str()), |ui| {
                ui.text(&zone.name, SM, color);
            });
            ui.name_tip(id, &name);
        });
    }

    fn lamps(
        &self,
        ui: &mut Ui,
        id: Id,
        zone: &Zone,
        lamps: &Lamps,
        hidden: bool,
        selection: Option<&Selection>,
    ) {
        if lamps.all.is_empty() {
            ui.boxed(Style::row().center(), |ui| no_leds(ui, zone));
            return;
        }
        let over = ui
            .pointer_in(id)
            .and_then(|(x, y)| lamps.at(x, y))
            .filter(|_| !hidden);
        let mut style = Style::col().h(lamps.h).hit().track();
        if hidden {
            style = style.fade(DIMMED);
        }
        if selection.is_some() {
            style = style.drag();
        }
        let shapes = self.shapes(zone, lamps, over.filter(|_| selection.is_some()), selection);
        ui.named(id, style, |ui| {
            ui.draw(Id::NONE, Style::row().cover(), None, shapes);
            // the lamp under the pointer: its name, and the hand where it can be selected
            let Some(over) = over else {
                return;
            };
            let lamp = ui.id(("lamp", over.leds.start));
            let mut style = Style::row()
                .at(over.at.x, over.at.y)
                .size(over.at.w, over.at.h)
                .hit();
            if selection.is_some() {
                style = style.cursor(Cursor::Hand);
            }
            ui.named(lamp, style, |_| {});
            if !matches!(zone.kind, ZoneKind::Single)
                && let Some(led) = self.desc.leds.get(over.leds.start)
            {
                ui.name_tip(lamp, &led.name);
            }
        });
    }

    fn shapes(
        &self,
        zone: &Zone,
        lamps: &Lamps,
        over: Option<&Lamp>,
        selection: Option<&Selection>,
    ) -> Vec<Draw> {
        let mut out = Vec::with_capacity(lamps.all.len());
        for lamp in &lamps.all {
            let color = self
                .colors
                .map(|all| all.get(lamp.leds.start).copied().unwrap_or(Rgb::BLACK));
            let fill = color.map_or(Color::CLEAR, |c| self.light(zone, c));
            let line = if over == Some(lamp) {
                theme::TEXT_MUTED
            } else if color.is_none() {
                theme::TEXT_DISABLED
            } else {
                theme::BORDER_STRONG
            };
            out.push(Draw::Shape(
                lamp.at,
                lamps.radius,
                fill,
                1.0,
                line,
                color.is_none(),
            ));
        }
        // the rings lie over the neighbours
        let chosen = |l: &&Lamp| {
            !l.leds.is_empty() && selection.is_some_and(|s| l.leds.clone().all(|i| s.contains(&i)))
        };
        for lamp in lamps.all.iter().filter(chosen) {
            let r = lamp.at;
            let ring = Rect::new(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0);
            let radius = lamps.radius + 4.0;
            out.push(Draw::Shape(ring, radius, Color::CLEAR, 2.0, theme::TEXT, false));
        }
        out
    }

    /// How an LED of the colour `c` looks.
    fn light(&self, zone: &Zone, c: Rgb) -> Color {
        let c = if zone.brightness_only {
            let v = (f32::from(c.intensity()) * self.intensity.clamp(0.0, 1.0)).round() as u8;
            Rgb::new(v, v, v)
        } else {
            c
        };
        if c == Rgb::BLACK { theme::LED_OFF } else { paint(c) }
    }
}

fn no_leds(ui: &mut Ui, zone: &Zone) {
    if matches!(zone.kind, ZoneKind::Linear) {
        ui.text("No LEDs", SM, theme::TEXT_MUTED);
    }
}

#[cfg(test)]
mod tests {
    use cc_core::{Bus, DeviceId, DeviceInfo, DeviceKind, Led};
    use cc_ui::stage::Stage;
    use cc_ui::ui::{Button, Mods};

    use super::*;

    /// A row of 4, a grid of 2 x 2 with one gap, and a lamp of 2 LEDs.
    fn device() -> DeviceDescription {
        let zone = |name: &str, kind, start, len| Zone {
            name: name.into(),
            kind,
            start,
            len,
            resizable: None,
            brightness_only: false,
        };
        DeviceDescription {
            info: DeviceInfo {
                id: DeviceId::hid(1, 2, None),
                name: "Test".into(),
                vendor: "Test".into(),
                kind: DeviceKind::Keyboard,
                bus: Bus::Hid,
                location: String::new(),
                serial: None,
                firmware: None,
            },
            zones: vec![
                zone("Row", ZoneKind::Linear, 0, 4),
                zone(
                    "Grid",
                    ZoneKind::Matrix {
                        width: 2,
                        height: 2,
                        map: vec![Some(0), None, Some(1), Some(2)],
                    },
                    4,
                    3,
                ),
                zone("Lamp", ZoneKind::Single, 7, 2),
            ],
            leds: (0..9)
                .map(|i| Led {
                    name: format!("LED {i}"),
                })
                .collect(),
            modes: Vec::new(),
            direct_mode: None,
            keepalive: None,
        }
    }

    #[test]
    fn a_row_shares_the_width_and_wraps_where_dots_get_too_small() {
        let mut d = device();
        let row = |d: &DeviceDescription, look: &Look, w| look.lay_out(d, &d.zones[0], w, false, 1.0);
        let wide = row(&d, &LARGE, 400.0);
        assert_eq!(
            wide.all[0].at,
            Rect::new(132.0, 0.0, 28.0, 28.0),
            "as large as they get, centred"
        );
        assert_eq!(wide.h, 28.0);
        let tight = row(&d, &SMALL, 72.0);
        assert_eq!(tight.all[3].at, Rect::new(57.0, 0.0, 15.0, 15.0));
        d.zones[0].len = 9;
        let long = row(&d, &LARGE, 100.0);
        assert_eq!(
            long.all.iter().filter(|l| l.at.y == 0.0).count(),
            4,
            "4 dots of 14 and their gaps"
        );
        assert_eq!(
            (long.all[8].at.x, long.all[8].at.y),
            (43.0, 44.0),
            "the last one is centred"
        );
        assert_eq!(long.h, 58.0);
        d.zones[0].len = 0;
        assert_eq!(row(&d, &LARGE, 100.0).all, []);
    }

    #[test]
    fn a_grid_keeps_its_gaps_and_its_largest_key() {
        let d = device();
        let grid = LARGE.lay_out(&d, &d.zones[1], 400.0, false, 1.0);
        let at: Vec<_> = grid
            .all
            .iter()
            .map(|l| (l.leds.start, l.at.x, l.at.y, l.at.w))
            .collect();
        assert_eq!(
            at,
            [
                (4, 144.0, 0.0, 54.0),
                (5, 144.0, 58.0, 54.0),
                (6, 202.0, 58.0, 54.0)
            ]
        );
        assert_eq!(grid.h, 112.0);
        // all keys have the same size, whatever the scale
        let grid = SMALL.lay_out(&d, &d.zones[1], 33.3, false, 1.25);
        for l in &grid.all {
            let (x, w) = (l.at.x * 1.25, l.at.w * 1.25);
            assert!(
                (x - x.round()).abs() < 0.001 && (w - w.round()).abs() < 0.001,
                "{l:?}"
            );
        }
    }

    #[test]
    fn a_single_zone_is_large_when_it_is_the_only_one() {
        let d = device();
        let single = |look: &Look, w, alone| look.lay_out(&d, &d.zones[2], w, alone, 1.0).all[0].at;
        assert_eq!(single(&SMALL, 300.0, true), Rect::new(0.0, 0.0, 192.0, 96.0));
        assert_eq!(single(&SMALL, 300.0, false), Rect::new(0.0, 0.0, 64.0, 32.0));
        assert_eq!(single(&LARGE, 500.0, true), Rect::new(190.0, 0.0, 120.0, 60.0));
    }

    struct App {
        desc: DeviceDescription,
        selection: Selection,
        stroke: Option<Stroke>,
        hidden: BTreeSet<usize>,
        menu: Option<usize>,
    }

    fn stage(hidden: &[usize]) -> Stage<impl cc_ui::ui::View> {
        let app = App {
            desc: device(),
            selection: Selection::new(),
            stroke: None,
            hidden: hidden.iter().copied().collect(),
            menu: None,
        };
        Stage::new(app, 400.0, 400.0, 1.0)
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            let preview = Preview {
                desc: &self.desc,
                colors: None,
                hidden: &self.hidden,
                intensity: 1.0,
                w: 400.0,
            };
            let pick = Pick {
                selection: &mut self.selection,
                stroke: &mut self.stroke,
            };
            if let Some((zone, _)) = preview.large(ui, true, Some(pick)) {
                self.menu = Some(zone);
            }
            ui.text(&format!("{:?} {:?}", self.selection, self.menu), SM, theme::TEXT);
        }
    }

    const CTRL: Mods = Mods {
        shift: false,
        ctrl: true,
    };

    #[test]
    fn a_drag_takes_every_led_on_its_way_also_in_the_next_zone() {
        let mut s = stage(&[]);
        let row = s.place("Row").expect("the row");
        let grid = s.place("Grid").expect("the grid");
        // from the first dot to the last one in a single jump
        let y = row.y + 28.0 + 8.0 + 14.0;
        s.drag((146.0, y), (254.0, y), Mods::default());
        assert!(s.has("{0, 1, 2, 3} None"), "{:?}", s.texts());
        // from the last dot down into the grid
        s.drag((254.0, y), (230.0, grid.y + 36.0 + 80.0), Mods::default());
        assert!(s.has("{3, 6} None"), "{:?}", s.texts());
        // Ctrl on a selected one takes away
        s.drag((254.0, y), (146.0, y), CTRL);
        assert!(s.has("{6} None"), "{:?}", s.texts());
    }

    #[test]
    fn a_zone_is_selected_by_its_name_or_its_lamp() {
        let mut s = stage(&[]);
        s.click("Select Lamp (Ctrl-click to add)");
        assert!(s.has("{7, 8} None"), "{:?}", s.texts());
        s.send(cc_ui::ui::Event::Key(cc_ui::ui::Key::Enter, CTRL));
        assert!(s.has("{} None"), "{:?}", s.texts());
        let lamp = s.place("Lamp").expect("the lamp");
        s.click_at(200.0, lamp.y + 60.0, Button::Left);
        assert!(s.has("{7, 8} None"), "{:?}", s.texts());
        s.click_at(20.0, lamp.y + 60.0, Button::Left);
        assert!(s.has("{7, 8} None"), "beside it nothing happens: {:?}", s.texts());
    }

    #[test]
    fn a_hidden_zone_only_has_its_menu() {
        let mut s = stage(&[2]);
        assert!(!s.has("Select Lamp (Ctrl-click to add)"));
        let lamp = s.place("Lamp").expect("the zone");
        s.click_at(200.0, lamp.y + 60.0, Button::Left);
        assert!(s.has("{} None"), "{:?}", s.texts());
        s.click_at(200.0, lamp.y + 60.0, Button::Right);
        assert!(s.has("{} Some(2)"), "{:?}", s.texts());
    }
}
