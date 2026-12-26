//! The picture of a device's LEDs in their current colours, where single ones are selected (ADR 0001 #22, #28, #50):
//! a key grid, rows of dots, or one lamp for a zone that lights as one.
//!
//! Without colours (an effect, or a device that shows its own light) the lamps are empty outlines, never made-up
//! colours. Zones that are only white are drawn white at the level of their colour.

use std::collections::BTreeSet;
use std::ops::Range;

use cc_core::{DeviceDescription, Rgb, Zone, ZoneKind};
use cc_ui::geom::{Color, Rect};
use cc_ui::style::{Cursor, Style};
use cc_ui::theme::{self, ROUND, SM};
use cc_ui::ui::{Access, Draw, Id, Phase, Role, Ui};
use cc_ui::widgets::{self as w, NumberField};

use super::color::lamp as glow;
use super::model;
use super::parts::DIMMED;
use super::select::{self, Selection, Sweep};

/// Least and greatest diameter of the dots of a row, and the room between them.
const DOT: (f32, f32) = (10.0, 24.0);
const DOT_GAP: f32 = 5.0;
/// Greatest side of a key, and the room between keys.
const KEY: f32 = 44.0;
const KEY_GAP: f32 = 3.0;
/// Size of the lamp of a zone that lights as one: on its own, and in the line of its zone.
const LAMP: (f32, f32) = (96.0, 28.0);
const CHIP: (f32, f32) = (72.0, 18.0);
/// Room between two zones, and between two that are only a line.
const ZONE_GAP: f32 = 14.0;
const LINE_GAP: f32 = 4.0;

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
    /// They stand in the line of their zone, this wide.
    chip: Option<f32>,
}

impl Lamps {
    fn at(&self, x: f32, y: f32) -> Option<&Lamp> {
        self.all.iter().find(|l| l.at.contains(x, y))
    }
}

/// Places the lamps of `zone` in the width `w`. All lamps of a zone get the same number of device pixels, and so do the
/// gaps, so that none looks different from its neighbour. `line`: the zone has a line with its name.
fn lay_out(desc: &DeviceDescription, zone: &Zone, w: f32, scale: f32, line: bool) -> Lamps {
    let leds = model::leds(desc, zone);
    let px = |v: f32| (v * scale + 0.01).floor();
    let room = px(w);
    let left = |used: f32| ((room - used) / 2.0).floor().max(0.0);
    let lamp = |leds: Range<usize>, x: f32, y: f32, w: f32, h: f32| Lamp {
        leds,
        at: Rect::new(x / scale, y / scale, w / scale, h / scale),
    };
    match &zone.kind {
        ZoneKind::Matrix { width, map, .. } => {
            let n = (*width as usize).max(1);
            let gap = px(KEY_GAP);
            let gaps = gap * (n - 1) as f32;
            let side = ((room.min(px(n as f32 * KEY)) - gaps) / n as f32)
                .floor()
                .max(1.0);
            let x0 = left(side * n as f32 + gaps);
            let place = |(i, led): (usize, &Option<u32>)| {
                let led = leds.start + led.map(|l| l as usize)?;
                let (x, y) = ((i % n) as f32 * (side + gap), (i / n) as f32 * (side + gap));
                let inside = leds.contains(&led);
                inside.then(|| lamp(led..led + 1, x0 + x, y, side, side))
            };
            let rows = map.len().div_ceil(n) as f32;
            Lamps {
                all: map.iter().enumerate().filter_map(place).collect(),
                radius: 4.0,
                h: (rows * (side + gap) - gap).max(0.0) / scale,
                chip: None,
            }
        }
        ZoneKind::Single if line => {
            let (w, h) = (px(CHIP.0), px(CHIP.1));
            Lamps {
                all: vec![lamp(leds, 0.0, 0.0, w, h)],
                radius: 5.0,
                h: h / scale,
                chip: Some(w / scale),
            }
        }
        ZoneKind::Single => {
            let (w, h) = (px(LAMP.0), px(LAMP.1));
            Lamps {
                all: vec![lamp(leds, left(w), 0.0, w, h)],
                radius: theme::RADIUS[0],
                h: h / scale,
                chip: None,
            }
        }
        ZoneKind::Linear => {
            let n = leds.len();
            let gap = px(DOT_GAP);
            let share = (room - n.saturating_sub(1) as f32 * gap) / n.max(1) as f32;
            let dot = share.floor().clamp(px(DOT.0), px(DOT.1));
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
                chip: None,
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

/// What was asked of a zone in its line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Its light on or off.
    On(usize, bool),
    /// Another number of LEDs.
    Leds(usize, usize),
}

/// What a picture shows.
#[derive(Debug)]
pub struct Preview<'a> {
    pub desc: &'a DeviceDescription,
    /// One colour per LED, if it is known what the device shows.
    pub colors: Option<&'a [Rgb]>,
    /// Zones are selected as a whole.
    pub by_zone: bool,
    /// The zones whose light is off.
    pub dark: &'a BTreeSet<usize>,
    /// How bright the light is, from 0 to 1.
    pub level: f32,
    /// Width of the picture.
    pub w: f32,
    /// Nothing about the zones can be changed now.
    pub disabled: bool,
}

/// A zone in the picture.
#[derive(Debug)]
struct Shown<'z> {
    index: usize,
    zone: &'z Zone,
    /// What it is called on screen.
    name: String,
    dark: bool,
    id: Id,
    /// It has a line with its name.
    line: bool,
    lamps: Lamps,
}

impl Preview<'_> {
    /// Adds the picture. Returns what was asked of a zone.
    pub fn show(&self, ui: &mut Ui, mut pick: Option<Pick<'_>>) -> Option<Asked> {
        let mut zones = Vec::new();
        for (index, zone) in self.desc.zones.iter().enumerate() {
            let dark = self.dark.contains(&index);
            // a device that is one row or grid needs no line about it
            let line = self.desc.zones.len() > 1 || dark || zone.resizable.is_some();
            zones.push(Shown {
                index,
                zone,
                name: model::zone_label(&zone.name),
                dark,
                id: ui.id(("zone", index)),
                line,
                lamps: lay_out(self.desc, zone, self.w, ui.scale(), line),
            });
        }
        if let Some(pick) = &mut pick {
            // LEDs at a point in the window
            let find = |ui: &Ui, (x, y): (f32, f32)| {
                zones.iter().filter(|z| !z.dark).find_map(|z| {
                    let r = ui.rect(z.id.with("lamps"))?;
                    let lamp = z.lamps.at(x - r.x, y - r.y)?;
                    let leds = if self.by_zone {
                        model::leds(self.desc, z.zone)
                    } else {
                        lamp.leds.clone()
                    };
                    Some(leds).filter(|l| !l.is_empty())
                })
            };
            for z in zones.iter().filter(|z| !z.dark) {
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
        let mut asked = None;
        ui.boxed(Style::col(), |ui| {
            for (i, z) in zones.iter().enumerate() {
                if i > 0 {
                    let lines = [&zones[i - 1], z].iter().all(|z| z.lamps.chip.is_some());
                    ui.space(0.0, if lines { LINE_GAP } else { ZONE_GAP });
                }
                let access = Access::new(Role::Group, z.name.as_str());
                ui.told(z.id, Style::col().gap(6.0), access, |ui| {
                    let mut pick = pick.as_mut().filter(|_| !z.dark);
                    if z.line {
                        let selection = pick.as_mut().map(|p| &mut *p.selection);
                        asked = self.head(ui, z, selection).or(asked);
                    }
                    if z.lamps.chip.is_none() {
                        self.lamps(ui, z, pick.map(|p| &*p.selection));
                    }
                });
            }
        });
        asked
    }

    /// The line above a zone: its name, which selects all of it, its lamp if it is only one, how many LEDs hang on it,
    /// and its switch.
    fn head(&self, ui: &mut Ui, z: &Shown<'_>, mut selection: Option<&mut Selection>) -> Option<Asked> {
        let (index, zone, dark) = (z.index, z.zone, z.dark);
        let mut asked = None;
        ui.boxed(Style::row().gap(10.0).min_h(theme::CONTROL_SM), |ui| {
            let fade = if dark { DIMMED } else { 1.0 };
            let name = Style::row().fill().min_w(0.0).fade(fade);
            ui.boxed(name, |ui| match selection.as_deref_mut() {
                None => ui.text_cut(&z.name, SM, theme::TEXT_MUTED),
                Some(selection) => {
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
                    let style = Style::row().h(theme::CONTROL_SM).min_w(0.0).radius(4.0);
                    let name = format!("Select {} (Ctrl-click to add)", z.name);
                    let access = Access::new(Role::Button, name.as_str());
                    ui.told(id, style.hit().click().focus(), access, |ui| {
                        ui.text_cut(&z.name, SM, color)
                    });
                    ui.name_tip(id, &name);
                }
            });
            if z.lamps.chip.is_some() {
                self.lamps(ui, z, selection.as_deref());
            }
            if let Some(range) = &zone.resizable {
                let field = NumberField {
                    name: &format!("LED count of {}", z.name),
                    value: zone.len as i64,
                    min: *range.start() as i64,
                    max: *range.end() as i64,
                    disabled: self.disabled || dark,
                };
                if let Some(len) = field.show(ui) {
                    asked = Some(Asked::Leds(index, len as usize));
                }
            }
            if let Some(on) = w::toggle(ui, &format!("{} on", z.name), !dark, self.disabled) {
                asked = Some(Asked::On(index, on));
            }
        });
        asked
    }

    fn lamps(&self, ui: &mut Ui, z: &Shown<'_>, selection: Option<&Selection>) {
        let (id, zone, lamps, dark) = (z.id.with("lamps"), z.zone, &z.lamps, z.dark);
        if lamps.all.is_empty() {
            return;
        }
        let over = ui
            .pointer_in(id)
            .and_then(|(x, y)| lamps.at(x, y))
            .filter(|_| !dark);
        let mut style = Style::col().h(lamps.h).hit().track();
        if let Some(w) = lamps.chip {
            style = style.w(w).rigid();
        }
        if dark {
            style = style.fade(DIMMED);
        }
        if selection.is_some() {
            style = style.drag();
        }
        let shapes = self.shapes(zone, lamps, dark, over.filter(|_| selection.is_some()), selection);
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
        dark: bool,
        over: Option<&Lamp>,
        selection: Option<&Selection>,
    ) -> Vec<Draw> {
        let mut out = Vec::with_capacity(lamps.all.len());
        for lamp in &lamps.all {
            let color = self.colors.map(|all| match all.get(lamp.leds.start) {
                Some(c) if zone.brightness_only => Rgb::new(c.intensity(), c.intensity(), c.intensity()),
                Some(c) if !dark => *c,
                _ => Rgb::BLACK,
            });
            let fill = color.map_or(Color::CLEAR, |c| glow(c, self.level));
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
        let row = |d: &DeviceDescription, w| lay_out(d, &d.zones[0], w, 1.0, true);
        let wide = row(&d, 400.0);
        let first = Rect::new(144.0, 0.0, 24.0, 24.0);
        assert_eq!(wide.all[0].at, first, "as large as they get, centred");
        assert_eq!(wide.h, 24.0);
        d.zones[0].len = 9;
        let long = row(&d, 100.0);
        let above = long.all.iter().filter(|l| l.at.y == 0.0).count();
        assert_eq!(above, 7, "dots of 10 and their gaps");
        let last = (long.all[8].at.x, long.all[8].at.y);
        assert_eq!(last, (52.0, 15.0), "the last ones are centred");
        assert_eq!(long.h, 25.0);
        d.zones[0].len = 0;
        assert_eq!(row(&d, 100.0).all, []);
    }

    #[test]
    fn a_grid_keeps_its_gaps_and_its_largest_key() {
        let d = device();
        let grid = lay_out(&d, &d.zones[1], 400.0, 1.0, true);
        let at: Vec<_> = grid
            .all
            .iter()
            .map(|l| (l.leds.start, l.at.x, l.at.y, l.at.w))
            .collect();
        assert_eq!(
            at,
            [
                (4, 156.0, 0.0, 42.0),
                (5, 156.0, 45.0, 42.0),
                (6, 201.0, 45.0, 42.0)
            ]
        );
        assert_eq!(grid.h, 87.0);
        // all keys have the same size, whatever the scale
        let grid = lay_out(&d, &d.zones[1], 33.3, 1.25, true);
        for l in &grid.all {
            let (x, w) = (l.at.x * 1.25, l.at.w * 1.25);
            assert!(
                (x - x.round()).abs() < 0.001 && (w - w.round()).abs() < 0.001,
                "{l:?}"
            );
        }
    }

    #[derive(Debug)]
    struct App {
        desc: DeviceDescription,
        selection: Selection,
        stroke: Option<Stroke>,
        dark: BTreeSet<usize>,
        by_zone: bool,
        asked: Option<Asked>,
    }

    fn stage(dark: &[usize]) -> Stage<App> {
        let app = App {
            desc: device(),
            selection: Selection::new(),
            stroke: None,
            dark: dark.iter().copied().collect(),
            by_zone: false,
            asked: None,
        };
        Stage::new(app, 400.0, 400.0, 1.0)
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            let preview = Preview {
                desc: &self.desc,
                colors: None,
                by_zone: self.by_zone,
                dark: &self.dark,
                level: 1.0,
                w: 400.0,
                disabled: false,
            };
            let pick = Pick {
                selection: &mut self.selection,
                stroke: &mut self.stroke,
            };
            self.asked = preview.show(ui, Some(pick)).or(self.asked);
        }
    }

    impl App {
        fn chosen(&self) -> Vec<usize> {
            self.selection.iter().copied().collect()
        }
    }

    const CTRL: Mods = Mods {
        shift: false,
        ctrl: true,
    };
    /// From the top of a zone to its lamps.
    const HEAD: f32 = theme::CONTROL_SM + 6.0;

    /// The middle of the lamp in the line of its zone.
    fn chip(s: &Stage<App>) -> (f32, f32) {
        let r = s.place("Lamp").expect("the lamp");
        (r.x + r.w - 36.0 - 10.0 - CHIP.0 / 2.0, r.y + r.h / 2.0)
    }

    #[test]
    fn a_drag_takes_every_led_on_its_way_also_in_the_next_zone() {
        let mut s = stage(&[]);
        let row = s.place("Row").expect("the row");
        let grid = s.place("Grid").expect("the grid");
        // from the first dot to the last one in a single jump
        let y = row.y + HEAD + 12.0;
        s.drag((156.0, y), (243.0, y), Mods::default());
        assert_eq!(s.app.chosen(), [0, 1, 2, 3]);
        // from the last dot down into the grid
        s.drag((243.0, y), (222.0, grid.y + HEAD + 60.0), Mods::default());
        assert_eq!(s.app.chosen(), [3, 6]);
        // Ctrl on a selected one takes away
        s.drag((243.0, y), (156.0, y), CTRL);
        assert_eq!(s.app.chosen(), [6]);
    }

    #[test]
    fn a_zone_is_selected_by_its_name_or_its_lamp() {
        let mut s = stage(&[]);
        s.click("Select Lamp (Ctrl-click to add)");
        assert_eq!(s.app.chosen(), [7, 8]);
        s.send(cc_ui::ui::Event::Key(cc_ui::ui::Key::Enter, CTRL));
        assert!(s.app.chosen().is_empty());
        let (x, y) = chip(&s);
        s.click_at(x, y, Button::Left);
        assert_eq!(s.app.chosen(), [7, 8]);
        s.click_at(x - CHIP.0, y, Button::Left);
        assert_eq!(s.app.chosen(), [7, 8], "beside it nothing happens");
    }

    #[test]
    fn where_zones_have_one_colour_all_of_a_zone_is_selected() {
        let mut s = stage(&[]);
        s.app.by_zone = true;
        let y = s.refresh().place("Row").expect("the row").y + HEAD + 12.0;
        s.click_at(156.0, y, Button::Left);
        assert_eq!(s.app.chosen(), [0, 1, 2, 3]);
        let at = chip(&s);
        s.drag(at, at, CTRL);
        assert_eq!(s.app.chosen(), [0, 1, 2, 3, 7, 8]);
    }

    #[test]
    fn a_dark_zone_only_has_its_switch() {
        let mut s = stage(&[2]);
        assert!(!s.has("Select Lamp (Ctrl-click to add)"));
        let (x, y) = chip(&s);
        s.click_at(x, y, Button::Left);
        assert_eq!((s.app.chosen(), s.app.asked), (Vec::new(), None));
        s.click("Lamp on");
        assert_eq!(s.app.asked, Some(Asked::On(2, true)));
        s.click("Row on");
        assert_eq!(s.app.asked, Some(Asked::On(0, false)));
    }

    #[test]
    fn a_connector_says_how_many_leds_hang_on_it() {
        let mut s = stage(&[]);
        assert!(!s.has("LED count of Row"));
        s.app.desc.zones[0].resizable = Some(0..=10);
        s.refresh().click("LED count of Row");
        s.key_with(cc_ui::ui::Key::Letter('a'), false, true)
            .type_text("6")
            .key(cc_ui::ui::Key::Enter);
        assert_eq!(s.app.asked, Some(Asked::Leds(0, 6)));
    }

    #[test]
    fn one_grid_needs_no_line_about_it() {
        let mut s = stage(&[]);
        s.app.desc.zones.drain(..1);
        s.app.desc.zones.truncate(1);
        assert!(!s.refresh().has("Grid on"));
    }
}
