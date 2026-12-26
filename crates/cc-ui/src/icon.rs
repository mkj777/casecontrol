//! Icons: SVG path data, drawn as strokes with round ends.
//!
//! A stroke with round caps and joins is exactly the set of points within half its width of the path, so an icon is
//! drawn from the distance of every pixel to the flattened path. No outline has to be built, at any size.

/// An icon as SVG path data on a 24 x 24 grid.
#[derive(Debug)]
pub struct Icon(pub &'static str);

/// Side of the grid the path data uses.
const GRID: f32 = 24.0;

type Point = (f32, f32);

/// Splits path data into commands and numbers ("1.5.5-3" is 1.5, 0.5, -3; arc flags are single digits).
struct Tokens<'a> {
    text: &'a [u8],
    at: usize,
}

impl Tokens<'_> {
    fn skip(&mut self) {
        while self
            .text
            .get(self.at)
            .is_some_and(|c| c.is_ascii_whitespace() || *c == b',')
        {
            self.at += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.text.get(self.at)?;
        c.is_ascii_alphabetic().then(|| {
            self.at += 1;
            c
        })
    }

    fn done(&mut self) -> bool {
        self.skip();
        self.at >= self.text.len()
    }

    fn flag(&mut self) -> bool {
        self.skip();
        let one = self.text.get(self.at) == Some(&b'1');
        self.at += 1;
        one
    }

    fn number(&mut self) -> f32 {
        self.skip();
        let start = self.at;
        let mut dot = false;
        while let Some(&c) = self.text.get(self.at) {
            let sign = (c == b'-' || c == b'+') && self.at == start;
            if !(c.is_ascii_digit() || sign || (c == b'.' && !dot)) {
                break;
            }
            dot |= c == b'.';
            self.at += 1;
        }
        std::str::from_utf8(&self.text[start..self.at])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0)
    }
}

/// The path as line segments on the grid.
fn flatten(path: &str) -> Vec<(Point, Point)> {
    let mut t = Tokens {
        text: path.as_bytes(),
        at: 0,
    };
    let mut out = Vec::new();
    let (mut p, mut start, mut control) = ((0.0, 0.0), (0.0, 0.0), None::<Point>);
    let mut cmd = b'M';
    while !t.done() {
        let before = t.at;
        if let Some(c) = t.command() {
            cmd = c;
        } else if cmd == b'M' {
            cmd = b'L';
        } else if cmd == b'm' {
            cmd = b'l';
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { p } else { (0.0, 0.0) };
        let mut line = |from: Point, to: Point| out.push((from, to));
        let mut next_control = None;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                p = (base.0 + t.number(), base.1 + t.number());
                start = p;
            }
            b'L' => {
                let to = (base.0 + t.number(), base.1 + t.number());
                line(p, to);
                p = to;
            }
            b'H' => {
                let to = (base.0 + t.number(), p.1);
                line(p, to);
                p = to;
            }
            b'V' => {
                let to = (p.0, base.1 + t.number());
                line(p, to);
                p = to;
            }
            b'C' | b'S' => {
                let mut pair = || (base.0 + t.number(), base.1 + t.number());
                let a = if cmd.eq_ignore_ascii_case(&b'S') {
                    control.map_or(p, |c: Point| (2.0 * p.0 - c.0, 2.0 * p.1 - c.1))
                } else {
                    pair()
                };
                let (b, to) = (pair(), pair());
                let mut from = p;
                const N: usize = 12;
                for i in 1..=N {
                    let u = i as f32 / N as f32;
                    let v = 1.0 - u;
                    let at = |p0: f32, p1: f32, p2: f32, p3: f32| {
                        v * v * v * p0 + 3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u * p3
                    };
                    let q = (at(p.0, a.0, b.0, to.0), at(p.1, a.1, b.1, to.1));
                    line(from, q);
                    from = q;
                }
                next_control = Some(b);
                p = to;
            }
            b'A' => {
                let (rx, ry, turn) = (t.number(), t.number(), t.number());
                let (large, sweep) = (t.flag(), t.flag());
                let to = (base.0 + t.number(), base.1 + t.number());
                arc(p, to, (rx, ry), turn.to_radians(), large, sweep, &mut line);
                p = to;
            }
            b'Z' => {
                line(p, start);
                p = start;
            }
            _ => break,
        }
        control = next_control;
        if t.at == before {
            break;
        }
    }
    out
}

/// An SVG arc as lines (the end point form of SVG 1.1, appendix F.6.5).
fn arc(
    from: Point,
    to: Point,
    r: Point,
    turn: f32,
    large: bool,
    sweep: bool,
    line: &mut impl FnMut(Point, Point),
) {
    if from == to || r.0 == 0.0 || r.1 == 0.0 {
        line(from, to);
        return;
    }
    let (sin, cos) = turn.sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let (mut rx, mut ry) = (r.0.abs(), r.1.abs());
    let grow = (x / rx).powi(2) + (y / ry).powi(2);
    if grow > 1.0 {
        rx *= grow.sqrt();
        ry *= grow.sqrt();
    }
    let den = (rx * y).powi(2) + (ry * x).powi(2);
    let k = (((rx * ry).powi(2) - den).max(0.0) / den).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let centre = (
        cos * cx - sin * cy + (from.0 + to.0) / 2.0,
        sin * cx + cos * cy + (from.1 + to.1) / 2.0,
    );
    let a0 = ((y - cy) / ry).atan2((x - cx) / rx);
    let a1 = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let tau = std::f32::consts::TAU;
    let mut span = a1 - a0;
    if sweep && span < 0.0 {
        span += tau;
    } else if !sweep && span > 0.0 {
        span -= tau;
    }
    let n = ((span.abs() * 24.0 / tau).ceil() as usize).max(2);
    let mut p = from;
    for i in 1..=n {
        let q = if i == n {
            to
        } else {
            let (s, c) = (a0 + span * i as f32 / n as f32).sin_cos();
            (
                centre.0 + cos * rx * c - sin * ry * s,
                centre.1 + sin * rx * c + cos * ry * s,
            )
        };
        line(p, q);
        p = q;
    }
}

/// A drawn icon: one coverage byte per pixel.
#[derive(Debug)]
pub struct Mask {
    /// Side in pixels, including one pixel of room around the icon.
    pub side: usize,
    /// `side * side` bytes.
    pub data: Vec<u8>,
}

/// Draws `icon` `size` device pixels large with `stroke` device pixels wide lines; without a stroke its shapes are
/// filled. The mask starts one pixel left of and above the icon's own corner.
pub fn draw(icon: &Icon, size: f32, stroke: f32) -> Mask {
    let side = size.ceil() as usize + 2;
    let k = size / GRID;
    let half = stroke / 2.0;
    let lines: Vec<(Point, Point)> = flatten(icon.0)
        .into_iter()
        .map(|(a, b)| ((a.0 * k + 1.0, a.1 * k + 1.0), (b.0 * k + 1.0, b.1 * k + 1.0)))
        .collect();
    let mut best = vec![f32::MAX; side * side];
    let reach = half + 1.0;
    for &((ax, ay), (bx, by)) in &lines {
        let (dx, dy) = (bx - ax, by - ay);
        let len = dx * dx + dy * dy;
        let range = |lo: f32, hi: f32| {
            let from = (lo.min(hi) - reach).floor().max(0.0) as usize;
            let to = ((lo.max(hi) + reach).ceil().max(0.0) as usize).min(side);
            from..to
        };
        for y in range(ay, by) {
            for x in range(ax, bx) {
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let t = if len > 0.0 {
                    ((px * dx + py * dy) / len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (ex, ey) = (px - t * dx, py - t * dy);
                let d = ex * ex + ey * ey;
                let b = &mut best[y * side + x];
                *b = b.min(d);
            }
        }
    }
    let inside = |i: usize| {
        let (x, y) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
        let right_of = |((ax, ay), (bx, by)): &&(Point, Point)| {
            (*ay > y) != (*by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax
        };
        lines.iter().filter(right_of).count() % 2 == 1
    };
    let cover = |(i, d): (usize, f32)| {
        let ink = if stroke > 0.0 {
            (half + 0.5 - d.sqrt()).clamp(0.0, 1.0) * stroke.min(1.0)
        } else if inside(i) {
            (0.5 + d.sqrt()).min(1.0)
        } else {
            (0.5 - d.sqrt()).max(0.0)
        };
        (ink * 255.0) as u8
    };
    let data = best.into_iter().enumerate().map(cover).collect();
    Mask { side, data }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons;

    #[test]
    fn numbers_run_into_each_other() {
        let mut t = Tokens {
            text: b"1.5.5-3 0112",
            at: 0,
        };
        assert_eq!((t.number(), t.number(), t.number()), (1.5, 0.5, -3.0));
        assert!(!t.flag());
        assert!(t.flag());
        assert_eq!(t.number(), 12.0);
        assert!(t.done());
    }

    #[test]
    fn a_circle_of_two_arcs_keeps_its_radius() {
        for ((x, y), _) in flatten("M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0") {
            let r = ((x - 12.0).powi(2) + (y - 12.0).powi(2)).sqrt();
            assert!((r - 10.0).abs() < 0.01, "{x} {y}");
        }
    }

    #[test]
    fn every_icon_is_drawn_inside_its_grid() {
        for icon in [
            &icons::SETTINGS,
            &icons::LIGHTBULB,
            &icons::SHIELD_ALERT,
            &icons::FAN,
            &icons::GAMEPAD_2,
            &icons::PIPETTE,
            &icons::REFRESH_CW,
            &icons::HEADSET,
        ] {
            let lines = flatten(icon.0);
            assert!(lines.len() > 3, "{icon:?}");
            for (_, (x, y)) in lines {
                assert!(
                    (0.5..=23.5).contains(&x) && (0.5..=23.5).contains(&y),
                    "{icon:?}: {x} {y}"
                );
            }
            let mask = draw(icon, 16.0, 16.0 * 2.0 / 24.0);
            let ink = mask.data.iter().filter(|m| **m > 0).count();
            assert!(ink > 30 && ink < 250, "{icon:?}: {ink}");
        }
    }

    #[test]
    fn without_a_stroke_a_shape_is_filled() {
        let mask = draw(&Icon("M4 4H20V12H4Z"), 24.0, 0.0);
        let at = |x: usize, y: usize| mask.data[y * mask.side + x];
        assert_eq!((at(5, 5), at(12, 8), at(20, 12)), (255, 255, 255));
        assert_eq!((at(4, 8), at(12, 4), at(21, 8), at(12, 13)), (0, 0, 0, 0));
        let ink: u32 = mask.data.iter().map(|m| u32::from(*m)).sum();
        assert_eq!(ink, 16 * 8 * 255);
    }

    #[test]
    fn a_horizontal_line_is_as_thick_as_its_stroke() {
        let mask = draw(&icons::MINUS, 24.0, 2.0);
        let column = 13;
        let sum: u32 = (0..mask.side)
            .map(|y| u32::from(mask.data[y * mask.side + column]))
            .sum();
        assert!((500..=520).contains(&sum), "{sum}");
    }
}
