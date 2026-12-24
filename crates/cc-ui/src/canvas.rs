//! Painting into a 32-bit pixel buffer.
//!
//! Everything is drawn on the CPU: the interface is flat, a repaint only touches what changed, and no graphics driver
//! has to be loaded for it (ADR 0001 #49 has the measurements). Shapes are anti-aliased from their distance to the
//! pixel centre; the buffer itself is always opaque.

use crate::geom::{Color, IRect};

/// A pixel buffer and the part of it that may be painted.
#[derive(Debug)]
pub struct Canvas<'a> {
    px: &'a mut [u32],
    stride: usize,
    bounds: IRect,
    clip: IRect,
}

/// Coverage of a glyph for the red, green and blue stripes of a pixel, three bytes per pixel.
#[derive(Debug, Clone, Copy)]
pub struct Lcd<'a> {
    /// Width in pixels.
    pub w: usize,
    /// `w * 3` bytes per row.
    pub data: &'a [u8],
}

/// `src` over `dst` with the coverage `a` (0 to 255).
#[inline]
fn over(dst: u32, src: u32, a: u32) -> u32 {
    // 0..=255 to 0..=256, so full coverage is exact
    let a = a + (a >> 7);
    let ia = 256 - a;
    let rb = ((dst & 0xFF_00FF) * ia + (src & 0xFF_00FF) * a) >> 8;
    let g = ((dst & 0x00_FF00) * ia + (src & 0x00_FF00) * a) >> 8;
    (rb & 0xFF_00FF) | (g & 0x00_FF00)
}

/// The error function, good to four digits (Abramowitz and Stegun 7.1.27).
fn erf(x: f32) -> f32 {
    let t = x.abs();
    let p = 1.0 + t * (0.278_393 + t * (0.230_389 + t * (0.000_972 + t * 0.078_108)));
    (1.0 - 1.0 / (p * p * p * p)).copysign(x)
}

/// How a rounded rectangle is filled and outlined.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Corner radius in device pixels; more than half the smaller side gives a pill or circle.
    pub radius: f32,
    /// Inside colour, may be clear.
    pub fill: Color,
    /// Outline width in device pixels, inside the rectangle.
    pub line: i32,
    /// Outline colour.
    pub stroke: Color,
    /// Dashes instead of a solid outline.
    pub dashed: bool,
}

impl<'a> Canvas<'a> {
    /// A canvas over `px`, rows of `stride` pixels, `h` rows of `w` visible pixels.
    pub fn new(px: &'a mut [u32], stride: usize, w: i32, h: i32) -> Self {
        assert!(w >= 0 && h >= 0 && stride >= w as usize && px.len() >= stride * h as usize);
        let bounds = IRect::new(0, 0, w, h);
        Self {
            px,
            stride,
            bounds,
            clip: bounds,
        }
    }

    /// Restricts painting to `clip`.
    pub fn set_clip(&mut self, clip: IRect) {
        self.clip = clip.intersect(self.bounds);
    }

    /// The part being painted.
    pub fn clip(&self) -> IRect {
        self.clip
    }

    fn row(&mut self, y: i32, l: i32, r: i32) -> &mut [u32] {
        let start = y as usize * self.stride;
        &mut self.px[start + l as usize..start + r as usize]
    }

    /// Fills `r`.
    pub fn fill(&mut self, r: IRect, c: Color) {
        let r = r.intersect(self.clip);
        if r.is_empty() || c.a() == 0 {
            return;
        }
        let v = c.0 & 0xFF_FFFF;
        for y in r.t..r.b {
            let row = self.row(y, r.l, r.r);
            if c.a() == 255 {
                row.fill(v);
            } else {
                for p in row {
                    *p = over(*p, v, c.a());
                }
            }
        }
    }

    /// Draws a rounded rectangle.
    pub fn shape(&mut self, r: IRect, s: Shape) {
        let vis = r.intersect(self.clip);
        if vis.is_empty() {
            return;
        }
        let radius = s.radius.min(r.w().min(r.h()) as f32 / 2.0).max(0.0);
        let corner = radius.ceil() as i32;
        let (fill, stroke) = (s.fill.0 & 0xFF_FFFF, s.stroke.0 & 0xFF_FFFF);
        let line = if s.stroke.a() == 0 { 0 } else { s.line };
        let inner = IRect::new(r.l + line, r.t + line, r.r - line, r.b - line);
        for y in vis.t..vis.b {
            let in_corner_row = y < r.t + corner || y >= r.b - corner;
            // the straight middle of this row
            let (ml, mr) = if in_corner_row {
                (r.l + corner, r.r - corner)
            } else {
                (r.l, r.r)
            };
            let edge_row = y < inner.t || y >= inner.b;
            let (a, b) = (ml.max(vis.l), mr.min(vis.r));
            if a < b {
                if line > 0 && (edge_row || s.dashed || !in_corner_row) {
                    for x in a..b {
                        let on_line = edge_row || x < inner.l || x >= inner.r;
                        let gap = s.dashed && on_line && {
                            let along = if edge_row { x - r.l } else { y - r.t };
                            (along / (3 * line).max(1)) % 2 == 1
                        };
                        // the plain middle in one go
                        if !on_line && !s.dashed {
                            let end = inner.r.min(b);
                            if s.fill.a() > 0 {
                                self.span(y, x, end, fill, s.fill.a());
                            }
                            if end < b {
                                self.span(y, end, b, stroke, s.stroke.a());
                            }
                            break;
                        }
                        if on_line && !gap {
                            self.span(y, x, x + 1, stroke, s.stroke.a());
                        } else if s.fill.a() > 0 {
                            self.span(y, x, x + 1, fill, s.fill.a());
                        }
                    }
                } else if s.fill.a() > 0 {
                    self.span(y, a, b, fill, s.fill.a());
                }
            }
            if !in_corner_row {
                continue;
            }
            let cy = y as f32 + 0.5;
            let dy = if y < r.t + corner {
                r.t as f32 + radius - cy
            } else {
                cy - (r.b as f32 - radius)
            }
            .max(0.0);
            for (from, to, centre, sign) in [
                (r.l, ml, r.l as f32 + radius, -1.0_f32),
                (mr, r.r, r.r as f32 - radius, 1.0),
            ] {
                for x in from.max(vis.l)..to.min(vis.r) {
                    let dx = ((x as f32 + 0.5 - centre) * sign).max(0.0);
                    let d = (dx * dx + dy * dy).sqrt();
                    let outer = (radius + 0.5 - d).clamp(0.0, 1.0);
                    if outer <= 0.0 {
                        continue;
                    }
                    let mut within = if line > 0 {
                        (radius - line as f32 + 0.5 - d).clamp(0.0, 1.0)
                    } else {
                        outer
                    };
                    if s.dashed && within < outer {
                        let along = dx.atan2(dy.max(0.001)) * radius;
                        if (along / (3 * line).max(1) as f32) as i32 % 2 == 1 {
                            within = 0.0;
                            if s.fill.a() == 0 {
                                continue;
                            }
                        }
                    }
                    let i = y as usize * self.stride + x as usize;
                    let mut p = self.px[i];
                    if s.fill.a() > 0 && within > 0.0 {
                        p = over(p, fill, (within * s.fill.a() as f32 + 0.5) as u32);
                    }
                    if line > 0 && outer > within {
                        // the outline covers what the fill left of this pixel
                        let share = if s.fill.a() == 255 && within < 1.0 {
                            (outer - within) / (1.0 - within)
                        } else {
                            outer - within
                        };
                        p = over(p, stroke, (share * s.stroke.a() as f32 + 0.5) as u32);
                    }
                    self.px[i] = p;
                }
            }
        }
    }

    #[inline]
    fn span(&mut self, y: i32, l: i32, r: i32, v: u32, a: u32) {
        let row = self.row(y, l, r);
        if a == 255 {
            row.fill(v);
        } else {
            for p in row {
                *p = over(*p, v, a);
            }
        }
    }

    /// Draws a one-byte-per-pixel coverage mask of width `w` in one colour.
    pub fn mask(&mut self, x: i32, y: i32, w: usize, data: &[u8], c: Color) {
        if w == 0 {
            return;
        }
        let v = c.0 & 0xFF_FFFF;
        for (i, line) in data.chunks_exact(w).enumerate() {
            let yy = y + i as i32;
            if yy < self.clip.t || yy >= self.clip.b {
                continue;
            }
            let (l, r) = (x.max(self.clip.l), (x + w as i32).min(self.clip.r));
            if l >= r {
                return;
            }
            let part = &line[(l - x) as usize..(r - x) as usize];
            for (p, &m) in self.row(yy, l, r).iter_mut().zip(part) {
                if m > 0 {
                    *p = over(*p, v, u32::from(m) * c.a() / 255);
                }
            }
        }
    }

    /// Draws a glyph with sub-pixel coverage. `curve` turns the coverage of each channel into its share of the colour.
    pub fn glyph(&mut self, x: i32, y: i32, g: Lcd<'_>, c: Color, curve: &[[u8; 256]; 3]) {
        if g.w == 0 {
            return;
        }
        let (cr, cg, cb, ca) = (c.r(), c.g(), c.b(), c.a());
        for (i, line) in g.data.chunks_exact(g.w * 3).enumerate() {
            let yy = y + i as i32;
            if yy < self.clip.t || yy >= self.clip.b {
                continue;
            }
            let (l, r) = (x.max(self.clip.l), (x + g.w as i32).min(self.clip.r));
            if l >= r {
                return;
            }
            let part = &line[(l - x) as usize * 3..(r - x) as usize * 3];
            for (p, m) in self.row(yy, l, r).iter_mut().zip(part.as_chunks::<3>().0) {
                if (m[0] | m[1] | m[2]) == 0 {
                    continue;
                }
                let blend = |shift: u32, to: u32, table: &[u8; 256], m: u8| {
                    let from = (*p >> shift) & 0xFF;
                    let a = u32::from(table[usize::from(m)]) * ca / 255;
                    ((from * (255 - a) + to * a + 127) / 255) << shift
                };
                *p = blend(16, cr, &curve[0], m[0])
                    | blend(8, cg, &curve[1], m[1])
                    | blend(0, cb, &curve[2], m[2]);
            }
        }
    }

    /// Draws straight-alpha `0xAARRGGBB` pixels, rows of `w`.
    pub fn image(&mut self, x: i32, y: i32, w: usize, data: &[u32]) {
        if w == 0 {
            return;
        }
        for (i, line) in data.chunks_exact(w).enumerate() {
            let yy = y + i as i32;
            if yy < self.clip.t || yy >= self.clip.b {
                continue;
            }
            let (l, r) = (x.max(self.clip.l), (x + w as i32).min(self.clip.r));
            if l >= r {
                return;
            }
            let part = &line[(l - x) as usize..(r - x) as usize];
            for (p, &s) in self.row(yy, l, r).iter_mut().zip(part) {
                *p = over(*p, s, s >> 24);
            }
        }
    }

    /// The blurred shadow of `r`, drawn only outside `r` (something opaque covers the inside).
    pub fn shadow(&mut self, r: IRect, offset_y: i32, sigma: f32, c: Color) {
        let reach = (sigma * 2.6).ceil() as i32;
        let cast = IRect::new(r.l, r.t + offset_y, r.r, r.b + offset_y);
        let area = cast.grow(reach).intersect(self.clip);
        if area.is_empty() {
            return;
        }
        let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
        let profile = |from: i32, to: i32, lo: i32, hi: i32| -> Vec<f32> {
            (from..to)
                .map(|v| {
                    let v = v as f32 + 0.5;
                    0.5 * (erf((v - lo as f32) * k) - erf((v - hi as f32) * k))
                })
                .collect()
        };
        let xs = profile(area.l, area.r, cast.l, cast.r);
        let ys = profile(area.t, area.b, cast.t, cast.b);
        // the panel's corners are round: stay a few pixels inside its edge
        let hole = r.grow(-(sigma as i32));
        let v = c.0 & 0xFF_FFFF;
        for (y, fy) in (area.t..area.b).zip(ys) {
            let inside_row = y >= hole.t && y < hole.b;
            for (p, (x, fx)) in self.row(y, area.l, area.r).iter_mut().zip((area.l..).zip(&xs)) {
                if inside_row && x >= hole.l && x < hole.r {
                    continue;
                }
                let a = (fy * fx * c.a() as f32 + 0.5) as u32;
                if a > 0 {
                    *p = over(*p, v, a);
                }
            }
        }
    }

    /// Fills the rounded rectangle `r` with a colour per pixel; `at` gets the position in `r` from 0 to 1.
    pub fn fill_with(&mut self, r: IRect, radius: f32, at: impl Fn(f32, f32) -> Color) {
        let vis = r.intersect(self.clip);
        if vis.is_empty() {
            return;
        }
        let radius = radius.min(r.w().min(r.h()) as f32 / 2.0);
        let (w, h) = (r.w().max(2) as f32 - 1.0, r.h().max(2) as f32 - 1.0);
        for y in vis.t..vis.b {
            let cy = y as f32 + 0.5;
            let dy = (r.t as f32 + radius - cy)
                .max(cy - (r.b as f32 - radius))
                .max(0.0);
            let v = (y - r.t) as f32 / h;
            for x in vis.l..vis.r {
                let cx = x as f32 + 0.5;
                let dx = (r.l as f32 + radius - cx)
                    .max(cx - (r.r as f32 - radius))
                    .max(0.0);
                let cover = if dx > 0.0 && dy > 0.0 {
                    (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if cover > 0.0 {
                    let i = y as usize * self.stride + x as usize;
                    self.px[i] = over(
                        self.px[i],
                        at((x - r.l) as f32 / w, v).0 & 0xFF_FFFF,
                        (cover * 255.0) as u32,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(w: i32, h: i32, draw: impl FnOnce(&mut Canvas<'_>)) -> Vec<u32> {
        let mut px = vec![0u32; (w * h) as usize];
        draw(&mut Canvas::new(&mut px, w as usize, w, h));
        px
    }

    const WHITE: Color = Color::rgb(0xFF_FFFF);
    const RED: Color = Color::rgb(0xFF_0000);

    fn plain(fill: Color, radius: f32) -> Shape {
        Shape {
            radius,
            fill,
            line: 0,
            stroke: Color::CLEAR,
            dashed: false,
        }
    }

    #[test]
    fn fill_stays_inside_the_clip() {
        let px = paint(4, 4, |c| {
            c.set_clip(IRect::new(1, 1, 3, 3));
            c.fill(IRect::new(-5, -5, 50, 50), WHITE);
        });
        assert_eq!(px.iter().filter(|p| **p == 0xFF_FFFF).count(), 4);
        assert_eq!(px[0], 0);
    }

    #[test]
    fn a_circle_covers_its_area_and_is_symmetric() {
        let n = 20;
        let px = paint(n, n, |c| c.shape(IRect::new(0, 0, n, n), plain(WHITE, 99.0)));
        let sum: f32 = px.iter().map(|p| (p & 0xFF) as f32 / 255.0).sum();
        let want = std::f32::consts::PI * 100.0;
        assert!((sum - want).abs() < 4.0, "{sum} is not about {want}");
        for y in 0..n as usize {
            for x in 0..n as usize {
                assert_eq!(px[y * 20 + x], px[(19 - y) * 20 + x]);
                assert_eq!(px[y * 20 + x], px[y * 20 + 19 - x]);
            }
        }
    }

    #[test]
    fn an_outline_leaves_the_inside_alone_when_there_is_no_fill() {
        let shape = Shape {
            radius: 3.0,
            fill: Color::CLEAR,
            line: 1,
            stroke: RED,
            dashed: false,
        };
        let px = paint(10, 10, |c| c.shape(IRect::new(0, 0, 10, 10), shape));
        assert_eq!(px[5 * 10 + 5], 0, "inside");
        assert_eq!(px[5 * 10], 0xFF_0000, "left edge");
        assert_eq!(px[5 * 10 + 9], 0xFF_0000, "right edge");
        assert_eq!(px[5], 0xFF_0000, "top edge");
        assert_eq!(px[0], 0, "outside the corner");
    }

    #[test]
    fn an_outlined_shape_has_no_dark_seam_between_fill_and_outline() {
        let shape = Shape {
            radius: 8.0,
            fill: WHITE,
            line: 1,
            stroke: WHITE,
            dashed: false,
        };
        let outlined = paint(16, 16, |c| c.shape(IRect::new(0, 0, 16, 16), shape));
        let filled = paint(16, 16, |c| c.shape(IRect::new(0, 0, 16, 16), plain(WHITE, 8.0)));
        for (a, b) in outlined.iter().zip(&filled) {
            assert!((a & 0xFF).abs_diff(b & 0xFF) <= 3, "{a:06X} {b:06X}");
        }
    }

    #[test]
    fn dashes_leave_gaps() {
        let shape = Shape {
            radius: 0.0,
            fill: Color::CLEAR,
            line: 1,
            stroke: WHITE,
            dashed: true,
        };
        let px = paint(12, 12, |c| c.shape(IRect::new(0, 0, 12, 12), shape));
        let lit = px[..12].iter().filter(|p| **p != 0).count();
        assert_eq!(lit, 6);
    }

    #[test]
    fn a_shadow_fades_with_the_distance() {
        let px = paint(60, 60, |c| {
            c.fill(IRect::new(0, 0, 60, 60), WHITE);
            c.shadow(IRect::new(20, 20, 40, 40), 0, 4.0, Color::rgb(0));
        });
        let at = |x: usize| px[30 * 60 + x] & 0xFF;
        assert!(at(18) < at(14) && at(14) < at(10));
        assert_eq!(at(2), 255);
        assert_eq!(at(30), 255, "the covered inside is not painted");
    }
}
