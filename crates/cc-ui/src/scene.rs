//! What a frame shows, as a list of drawing steps, and what changed since the last one.
//!
//! The window is divided into cells. Every step leaves a trace of itself in the cells it touches; a cell whose trace is
//! the same as in the last frame looks the same and is not painted again.

use std::rc::Rc;

use crate::canvas::{Canvas, Shape};
use crate::geom::{Color, IRect};
use crate::icon::Mask;
use crate::text::{Fonts, Paragraph};

/// Side of a cell in device pixels.
const CELL: i32 = 64;

/// A picture with alpha, `0xAARRGGBB`, not multiplied.
#[derive(Debug, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels; the height follows from the number of pixels.
    pub w: usize,
    /// The pixels, top row first.
    pub px: Vec<u32>,
}

/// One drawing step, in device pixels.
#[derive(Debug, Clone)]
pub enum Step {
    /// A filled and outlined rounded rectangle.
    Shape(IRect, Shape),
    /// The shadow around a panel.
    Shadow(IRect, i32, f32, Color),
    /// A laid out text with its top left corner.
    Text(Rc<Paragraph>, f32, f32, Color),
    /// An icon with its top left corner.
    Icon(Rc<Mask>, i32, i32, Color),
    /// A picture with its top left corner.
    Image(Rc<Image>, i32, i32),
    /// The disc of all hues and saturations with its opacity.
    Disc(IRect, f32),
    /// Colours side by side with the corner radius; soft ones run into each other.
    Band(IRect, f32, Rc<[Color]>, bool),
}

#[derive(Debug)]
struct Item {
    /// The part of the window the step may change.
    area: IRect,
    step: Step,
}

/// Mixes `v` into the hash `h`.
fn mix(h: u64, v: u64) -> u64 {
    (h.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95)
}

fn pair(a: i32, b: i32) -> u64 {
    (u64::from(a as u32) << 32) | u64::from(b as u32)
}

impl Step {
    fn trace(&self) -> u64 {
        let rect = |tag: u64, r: &IRect| mix(mix(tag, pair(r.l, r.t)), pair(r.r, r.b));
        match self {
            Self::Shape(r, s) => {
                let h = mix(rect(1, r), pair(s.fill.0 as i32, s.stroke.0 as i32));
                mix(
                    h,
                    pair(s.radius.to_bits() as i32, s.line * 2 + i32::from(s.dashed)),
                )
            }
            Self::Shadow(r, dy, sigma, c) => {
                mix(mix(rect(2, r), pair(*dy, sigma.to_bits() as i32)), u64::from(c.0))
            }
            Self::Text(p, x, y, c) => {
                let h = mix(3, Rc::as_ptr(p) as u64);
                mix(
                    mix(h, pair(x.to_bits() as i32, y.to_bits() as i32)),
                    u64::from(c.0),
                )
            }
            Self::Icon(m, x, y, c) => mix(mix(mix(4, Rc::as_ptr(m) as u64), pair(*x, *y)), u64::from(c.0)),
            Self::Image(i, x, y) => mix(mix(5, Rc::as_ptr(i) as u64), pair(*x, *y)),
            Self::Disc(r, fade) => mix(rect(6, r), u64::from(fade.to_bits())),
            Self::Band(r, radius, colors, soft) => {
                let h = mix(rect(7, r), pair(radius.to_bits() as i32, i32::from(*soft)));
                colors.iter().fold(h, |h, c| mix(h, u64::from(c.0)))
            }
        }
    }

    fn bounds(&self, scale: f32) -> IRect {
        match self {
            Self::Shape(r, _) | Self::Disc(r, _) | Self::Band(r, ..) => *r,
            Self::Shadow(r, dy, sigma, _) => {
                let reach = (sigma * 2.6).ceil() as i32;
                r.union(IRect::new(r.l, r.t + dy, r.r, r.b + dy)).grow(reach)
            }
            Self::Text(p, x, y, _) => {
                // glyphs may reach a little past their advance
                let (x, y) = (x.floor() as i32, y.floor() as i32);
                IRect::new(
                    x,
                    y,
                    x + (p.w * scale).ceil() as i32,
                    y + (p.h * scale).ceil() as i32,
                )
                .grow(3)
            }
            Self::Icon(m, x, y, _) => IRect::new(*x, *y, x + m.side as i32, y + m.side as i32),
            Self::Image(i, x, y) => IRect::new(*x, *y, x + i.w as i32, y + (i.px.len() / i.w.max(1)) as i32),
        }
    }
}

/// How far from the middle of the colour disc the full saturation is reached, as a part of its radius. The rim beyond
/// it is pure, so that a pure colour is easy to hit.
pub const DISC_FULL: f32 = 0.92;

/// The colour at a point of the disc, from -1 to 1 to the right and down: white in the middle, red at the right, the
/// hues against the clock.
fn disc_color(x: f32, y: f32) -> Color {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    // the angle by a polynomial, good to a thousandth of a turn: this is asked for every pixel
    let (ax, ay) = (x.abs(), y.abs());
    let a = ax.min(ay) / ax.max(ay).max(1e-6);
    let s = a * a;
    let mut angle = ((-0.046_496_47 * s + 0.159_314_22) * s - 0.327_622_76) * s * a + a;
    if ay > ax {
        angle = FRAC_PI_2 - angle;
    }
    if x < 0.0 {
        angle = PI - angle;
    }
    if y > 0.0 {
        angle = TAU - angle;
    }
    let (h, full) = (angle * 3.0 / PI, ((x * x + y * y).sqrt() / DISC_FULL).min(1.0));
    let ch = |n: f32| {
        let k = (n + h) % 6.0;
        ((1.0 - full * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
    };
    Color::from_rgb(ch(5.0), ch(3.0), ch(1.0))
}

/// The colour of every column of a band `w` pixels wide.
fn columns(colors: &[Color], soft: bool, w: i32) -> Vec<Color> {
    let (n, w) = (colors.len(), w.max(1) as f32);
    let at = |x: f32| {
        let t = x / w * n as f32;
        if soft {
            // the first and the last colour have room of their own at the ends
            let t = (t - 0.5).clamp(0.0, (n - 1) as f32);
            let i = t as usize;
            colors[i].mix(colors[(i + 1).min(n - 1)], t.fract())
        } else {
            colors[(t as usize).min(n - 1)]
        }
    };
    (0..w as i32).map(|x| at(x as f32 + 0.5)).collect()
}

/// The drawing steps of a frame.
#[derive(Debug, Default)]
pub struct Scene {
    items: Vec<Item>,
    traces: Vec<u64>,
    size: (i32, i32),
    scale: f32,
}

impl Scene {
    /// An empty scene for a window of `w` x `h` device pixels.
    pub fn new(w: i32, h: i32, scale: f32) -> Self {
        let cells = (w.div_ceil_cell() * h.div_ceil_cell()) as usize;
        Self {
            items: Vec::with_capacity(512),
            traces: vec![0; cells],
            size: (w, h),
            scale,
        }
    }

    /// Adds a step that may only change `clip`.
    pub fn push(&mut self, step: Step, clip: IRect) {
        let window = IRect::new(0, 0, self.size.0, self.size.1);
        let area = step.bounds(self.scale).intersect(clip).intersect(window);
        if area.is_empty() {
            return;
        }
        let trace = mix(step.trace(), mix(pair(area.l, area.t), pair(area.r, area.b)));
        let cols = self.size.0.div_ceil_cell();
        for cy in area.t / CELL..=(area.b - 1) / CELL {
            for cx in area.l / CELL..=(area.r - 1) / CELL {
                let cell = &mut self.traces[(cy * cols + cx) as usize];
                *cell = mix(*cell, trace);
            }
        }
        self.items.push(Item { area, step });
    }

    /// The parts that look different from `before`, as rectangles that do not overlap.
    pub fn changes(&self, before: &Self) -> Vec<IRect> {
        let (w, h) = self.size;
        let window = IRect::new(0, 0, w, h);
        if self.size != before.size || self.scale != before.scale {
            return if window.is_empty() {
                Vec::new()
            } else {
                vec![window]
            };
        }
        let cols = w.div_ceil_cell();
        let mut done: Vec<IRect> = Vec::new();
        for cy in 0..h.div_ceil_cell() {
            let differs = |cx: i32| {
                let i = (cy * cols + cx) as usize;
                self.traces[i] != before.traces[i]
            };
            let mut cx = 0;
            while cx < cols {
                if !differs(cx) {
                    cx += 1;
                    continue;
                }
                let from = cx;
                while cx < cols && differs(cx) {
                    cx += 1;
                }
                let r = IRect::new(from * CELL, cy * CELL, cx * CELL, (cy + 1) * CELL).intersect(window);
                // grow the same span of the row above
                match done.iter_mut().find(|d| d.b == r.t && d.l == r.l && d.r == r.r) {
                    Some(d) => d.b = r.b,
                    None => done.push(r),
                }
            }
        }
        done
    }

    /// Paints the part of the window that `canvas` covers.
    pub fn paint(&self, canvas: &mut Canvas<'_>, fonts: &mut Fonts) {
        for item in &self.items {
            let part = item.area.intersect(canvas.part());
            if part.is_empty() {
                continue;
            }
            canvas.set_clip(part);
            match &item.step {
                Step::Shape(r, s) => {
                    if s.radius == 0.0 && s.line == 0 {
                        canvas.fill(*r, s.fill);
                    } else {
                        canvas.shape(*r, *s);
                    }
                }
                Step::Shadow(r, dy, sigma, c) => canvas.shadow(*r, *dy, *sigma, *c),
                Step::Text(p, x, y, c) => fonts.draw(canvas, p, *x, *y, *c),
                Step::Icon(m, x, y, c) => canvas.mask(*x, *y, m.side, &m.data, *c),
                Step::Image(i, x, y) => canvas.image(*x, *y, i.w, &i.px),
                Step::Disc(r, fade) => {
                    let at = |x: f32, y: f32| disc_color(2.0 * x - 1.0, 2.0 * y - 1.0).fade(*fade);
                    canvas.fill_with(*r, r.w() as f32, at);
                }
                Step::Band(r, radius, colors, soft) if !colors.is_empty() => {
                    let columns = columns(colors, *soft, r.w());
                    let last = columns.len() - 1;
                    let at = |x: f32, _| columns[((x * last as f32 + 0.5) as usize).min(last)];
                    canvas.fill_with(*r, *radius, at);
                }
                Step::Band(..) => {}
            }
        }
    }
}

trait Cells {
    fn div_ceil_cell(self) -> i32;
}

impl Cells for i32 {
    fn div_ceil_cell(self) -> i32 {
        (self + CELL - 1) / CELL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dot(x: i32, y: i32, color: u32) -> Step {
        Step::Shape(
            IRect::new(x, y, x + 10, y + 10),
            Shape {
                radius: 0.0,
                fill: Color::rgb(color),
                line: 0,
                stroke: Color::CLEAR,
                dashed: false,
            },
        )
    }

    fn scene(steps: &[Step]) -> Scene {
        let mut s = Scene::new(300, 200, 1.0);
        for step in steps {
            s.push(step.clone(), IRect::new(0, 0, 300, 200));
        }
        s
    }

    #[test]
    fn an_equal_frame_changes_nothing() {
        let steps = [dot(5, 5, 1), dot(100, 100, 2)];
        assert!(scene(&steps).changes(&scene(&steps)).is_empty());
    }

    #[test]
    fn only_the_cells_that_differ_are_painted() {
        let a = scene(&[dot(5, 5, 1), dot(100, 100, 2)]);
        let b = scene(&[dot(5, 5, 1), dot(100, 100, 3)]);
        assert_eq!(b.changes(&a), vec![IRect::new(64, 64, 128, 128)]);
    }

    #[test]
    fn a_step_that_left_is_a_change() {
        let a = scene(&[dot(5, 5, 1)]);
        assert_eq!(scene(&[]).changes(&a), vec![IRect::new(0, 0, 64, 64)]);
    }

    #[test]
    fn neighbouring_cells_become_one_rectangle_and_stop_at_the_window() {
        let wide = Step::Shape(
            IRect::new(0, 0, 300, 200),
            Shape {
                radius: 0.0,
                fill: Color::rgb(1),
                line: 0,
                stroke: Color::CLEAR,
                dashed: false,
            },
        );
        assert_eq!(
            scene(&[wide]).changes(&scene(&[])),
            vec![IRect::new(0, 0, 300, 200)]
        );
    }

    #[test]
    fn hues_go_around_the_disc_and_fade_to_white_in_its_middle() {
        let near = |a: Color, b: u32| {
            let b = Color::rgb(b);
            let far = |x: u32, y: u32| x.abs_diff(y) > 3;
            assert!(
                !(far(a.r(), b.r()) || far(a.g(), b.g()) || far(a.b(), b.b())),
                "{a:?} {b:?}"
            );
        };
        let want = [
            (0.0, 0xFF_0000),
            (60.0, 0xFF_FF00),
            (120.0, 0x00_FF00),
            (180.0, 0x00_FFFF),
            (240.0, 0x00_00FF),
            (300.0, 0xFF_00FF),
            (359.9, 0xFF_0000),
        ];
        for (hue, rgb) in want {
            let a = f32::to_radians(hue);
            near(disc_color(a.cos(), -a.sin()), rgb);
            near(disc_color(a.cos() * DISC_FULL, -a.sin() * DISC_FULL), rgb);
        }
        near(disc_color(0.0, 0.0), 0xFF_FFFF);
        near(disc_color(DISC_FULL / 2.0, 0.0), 0xFF_8080);
    }

    #[test]
    fn a_band_shows_every_colour_and_soft_ones_run_into_each_other() {
        let (black, white) = (Color::rgb(0), Color::rgb(0xFF_FFFF));
        assert_eq!(columns(&[black, white], false, 4), [black, black, white, white]);
        assert_eq!(columns(&[white], true, 3), [white; 3]);
        let soft = columns(&[black, white], true, 100);
        assert_eq!(
            (soft[0], soft[24], soft[75], soft[99]),
            (black, black, white, white)
        );
        assert!(soft.windows(2).all(|p| p[0].r() <= p[1].r()));
        assert!((120..=136).contains(&soft[50].r()), "{:?}", soft[50]);
    }

    #[test]
    fn a_band_of_other_colours_is_a_change() {
        let band = |c: u32| {
            let colors: Rc<[Color]> = [Color::rgb(c), Color::rgb(5)].into();
            scene(&[Step::Band(IRect::new(0, 0, 40, 10), 3.0, colors, true)])
        };
        assert!(band(1).changes(&band(1)).is_empty());
        assert_eq!(band(1).changes(&band(2)).len(), 1);
    }
}
