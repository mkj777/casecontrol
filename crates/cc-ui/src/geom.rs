//! Points, rectangles and colours.
//!
//! Layout works in logical pixels ([`Rect`], 96 per inch), painting in device pixels ([`IRect`]).

/// A rectangle in logical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// The rectangle at `x`, `y` with the size `w` x `h`.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// Right edge.
    pub fn right(self) -> f32 {
        self.x + self.w
    }

    /// Bottom edge.
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// Whether the point lies inside (the right and bottom edges are outside).
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Smaller by `by` on every side (larger when negative).
    pub fn inset(self, by: f32) -> Self {
        Self::new(
            self.x + by,
            self.y + by,
            (self.w - 2.0 * by).max(0.0),
            (self.h - 2.0 * by).max(0.0),
        )
    }

    /// The part both rectangles cover (empty when they do not touch).
    pub fn intersect(self, o: Self) -> Self {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Self::new(
            x,
            y,
            (self.right().min(o.right()) - x).max(0.0),
            (self.bottom().min(o.bottom()) - y).max(0.0),
        )
    }

    /// The device rectangle at `scale`: every edge rounded on its own, so neighbours stay neighbours.
    pub fn to_device(self, scale: f32) -> IRect {
        IRect {
            l: (self.x * scale).round() as i32,
            t: (self.y * scale).round() as i32,
            r: (self.right() * scale).round() as i32,
            b: (self.bottom() * scale).round() as i32,
        }
    }
}

/// A rectangle in device pixels; `r` and `b` are outside.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct IRect {
    /// Left.
    pub l: i32,
    /// Top.
    pub t: i32,
    /// Right (exclusive).
    pub r: i32,
    /// Bottom (exclusive).
    pub b: i32,
}

impl IRect {
    /// From the four edges.
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> Self {
        Self { l, t, r, b }
    }

    /// Width.
    pub fn w(self) -> i32 {
        self.r - self.l
    }

    /// Height.
    pub fn h(self) -> i32 {
        self.b - self.t
    }

    /// Covers no pixel.
    pub fn is_empty(self) -> bool {
        self.r <= self.l || self.b <= self.t
    }

    /// The part both cover.
    pub fn intersect(self, o: Self) -> Self {
        Self::new(self.l.max(o.l), self.t.max(o.t), self.r.min(o.r), self.b.min(o.b))
    }

    /// The smallest rectangle around both; an empty one does not count.
    pub fn union(self, o: Self) -> Self {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Self::new(self.l.min(o.l), self.t.min(o.t), self.r.max(o.r), self.b.max(o.b))
    }

    /// Larger by `by` on every side.
    pub fn grow(self, by: i32) -> Self {
        Self::new(self.l - by, self.t - by, self.r + by, self.b + by)
    }
}

/// A colour with alpha, `0xAARRGGBB`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color(pub u32);

impl std::fmt::Debug for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:08X}", self.0)
    }
}

impl Color {
    /// Draws nothing.
    pub const CLEAR: Self = Self(0);

    /// An opaque colour, `0xRRGGBB`.
    pub const fn rgb(v: u32) -> Self {
        Self(0xFF00_0000 | (v & 0xFF_FFFF))
    }

    /// An opaque colour from its channels.
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }

    /// Alpha, 0 to 255.
    pub const fn a(self) -> u32 {
        self.0 >> 24
    }

    /// Red.
    pub const fn r(self) -> u32 {
        (self.0 >> 16) & 0xFF
    }

    /// Green.
    pub const fn g(self) -> u32 {
        (self.0 >> 8) & 0xFF
    }

    /// Blue.
    pub const fn b(self) -> u32 {
        self.0 & 0xFF
    }

    /// The same colour with its alpha times `by` (0 to 1).
    pub fn fade(self, by: f32) -> Self {
        let a = (self.a() as f32 * by.clamp(0.0, 1.0)).round() as u32;
        Self((a << 24) | (self.0 & 0xFF_FFFF))
    }

    /// Between `self` (0) and `to` (1). A clear end only fades.
    pub fn mix(self, to: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return to;
        }
        if self.a() == 0 {
            return to.fade(t);
        }
        if to.a() == 0 {
            return self.fade(1.0 - t);
        }
        let ch = |shift: u32| {
            let (a, b) = (((self.0 >> shift) & 0xFF) as f32, ((to.0 >> shift) & 0xFF) as f32);
            ((a + (b - a) * t).round() as u32) << shift
        };
        Self(ch(24) | ch(16) | ch(8) | ch(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_stay_neighbours_on_the_device() {
        let (a, b) = (Rect::new(0.0, 0.0, 10.3, 5.0), Rect::new(10.3, 0.0, 7.7, 5.0));
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            assert_eq!(a.to_device(scale).r, b.to_device(scale).l);
        }
    }

    #[test]
    fn colours_mix_and_fade() {
        let (black, white) = (Color::rgb(0), Color::rgb(0xFF_FFFF));
        assert_eq!(black.mix(white, 0.5), Color::rgb(0x80_8080));
        assert_eq!(Color::CLEAR.mix(white, 0.5), white.fade(0.5));
        assert_eq!(white.mix(Color::CLEAR, 1.0), Color::CLEAR);
        assert_eq!(white.fade(0.0).a(), 0);
    }
}
