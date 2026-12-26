//! How a box is laid out and what it looks like.

use crate::geom::Color;

/// Where children stand across the direction they run in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// At the top or left.
    Start,
    /// In the middle.
    Center,
    /// At the bottom or right.
    End,
    /// As large as the box.
    Stretch,
}

/// Where the free room along the children goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Justify {
    /// After the last child.
    Start,
    /// Half before the first, half after the last.
    Center,
    /// Before the first child.
    End,
    /// Between the children.
    Between,
}

/// The mouse pointer over a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cursor {
    /// The arrow.
    #[default]
    Arrow,
    /// The hand, over buttons.
    Hand,
    /// The I-beam, over text.
    Text,
    /// The cross, over colour areas.
    Cross,
}

/// What a box does, as bits of [`Style::flags`].
pub(crate) mod flag {
    /// Takes the pointer; what lies below does not get it.
    pub const HIT: u32 = 1;
    /// Can be clicked.
    pub const CLICK: u32 = 1 << 1;
    /// Can have the keyboard focus.
    pub const FOCUS: u32 = 1 << 2;
    /// Wants press, moves and release of the pointer.
    pub const DRAG: u32 = 1 << 3;
    /// Has a context menu.
    pub const MENU: u32 = 1 << 4;
    /// Cuts off what does not fit.
    pub const CLIP: u32 = 1 << 5;
    /// Scrolls what does not fit.
    pub const SCROLL: u32 = 1 << 6;
    /// Wants to know every pointer move.
    pub const TRACK: u32 = 1 << 7;
    /// It and everything in it is out of order.
    pub const INERT: u32 = 1 << 8;
    /// Moves the window.
    pub const CAPTION: u32 = 1 << 9;
    /// Is the maximize button.
    pub const MAXIMIZE: u32 = 1 << 10;
    /// Takes typed text: letters, Enter and Space are not clicks.
    pub const EDIT: u32 = 1 << 11;
    /// Gets the focus when its dialog opens.
    pub const FIRST: u32 = 1 << 12;
    /// Covers its parent instead of standing in its row or column.
    pub const COVER: u32 = 1 << 13;
    /// Its text can be selected and copied.
    pub const SELECT: u32 = 1 << 14;
    /// The focus ring lies inside.
    pub const RING_IN: u32 = 1 << 15;
    /// Shows the focus in its own way.
    pub const NO_RING: u32 = 1 << 16;
}

/// Sides of a box that have a line, as bits.
pub(crate) mod side {
    pub const LEFT: u8 = 1;
    pub const TOP: u8 = 2;
    pub const RIGHT: u8 = 4;
    pub const BOTTOM: u8 = 8;
    pub const ALL: u8 = 15;
}

/// Layout and look of a box. Lengths are logical pixels.
#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub(crate) col: bool,
    pub(crate) wrap: bool,
    pub(crate) gap: (f32, f32),
    pub(crate) pad: [f32; 4],
    pub(crate) w: Option<f32>,
    pub(crate) h: Option<f32>,
    pub(crate) min_w: Option<f32>,
    pub(crate) max_w: f32,
    pub(crate) min_h: f32,
    pub(crate) max_h: f32,
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    pub(crate) from_zero: bool,
    pub(crate) align: Align,
    pub(crate) justify: Justify,
    pub(crate) own: Option<Align>,
    pub(crate) at: Option<(f32, f32)>,
    pub(crate) fill: Color,
    pub(crate) line: Color,
    pub(crate) sides: u8,
    pub(crate) radius: f32,
    pub(crate) dashed: bool,
    pub(crate) shadow: bool,
    pub(crate) fade: f32,
    pub(crate) cursor: Cursor,
    pub(crate) flags: u32,
}

impl Style {
    const BASE: Self = Self {
        col: false,
        wrap: false,
        gap: (0.0, 0.0),
        pad: [0.0; 4],
        w: None,
        h: None,
        min_w: None,
        max_w: f32::MAX,
        min_h: 0.0,
        max_h: f32::MAX,
        grow: 0.0,
        shrink: 1.0,
        from_zero: false,
        align: Align::Center,
        justify: Justify::Start,
        own: None,
        at: None,
        fill: Color::CLEAR,
        line: Color::CLEAR,
        sides: 0,
        radius: 0.0,
        dashed: false,
        shadow: false,
        fade: 1.0,
        cursor: Cursor::Arrow,
        flags: 0,
    };

    /// Children side by side, centred on each other.
    pub const fn row() -> Self {
        Self::BASE
    }

    /// Children below each other, as wide as the box.
    pub const fn col() -> Self {
        Self {
            col: true,
            align: Align::Stretch,
            ..Self::BASE
        }
    }

    /// Room between the children, also between wrapped lines.
    pub const fn gap(mut self, gap: f32) -> Self {
        self.gap = (gap, gap);
        self
    }

    /// Room between the children along and across the direction they run in.
    pub const fn gaps(mut self, along: f32, across: f32) -> Self {
        self.gap = (along, across);
        self
    }

    /// Room inside, on all sides.
    pub const fn pad(self, by: f32) -> Self {
        self.pads(by, by, by, by)
    }

    /// Room inside, left and right, top and bottom.
    pub const fn pad2(self, x: f32, y: f32) -> Self {
        self.pads(x, y, x, y)
    }

    /// Room inside, per side.
    pub const fn pads(mut self, left: f32, top: f32, right: f32, bottom: f32) -> Self {
        self.pad = [left, top, right, bottom];
        self
    }

    /// Fixed width.
    pub const fn w(mut self, w: f32) -> Self {
        self.w = Some(w);
        self
    }

    /// Fixed height.
    pub const fn h(mut self, h: f32) -> Self {
        self.h = Some(h);
        self
    }

    /// Fixed width and height.
    pub const fn size(self, w: f32, h: f32) -> Self {
        self.w(w).h(h)
    }

    /// Smallest width. Zero lets the box get narrower than its content.
    pub const fn min_w(mut self, w: f32) -> Self {
        self.min_w = Some(w);
        self
    }

    /// Largest width.
    pub const fn max_w(mut self, w: f32) -> Self {
        self.max_w = w;
        self
    }

    /// Smallest height.
    pub const fn min_h(mut self, h: f32) -> Self {
        self.min_h = h;
        self
    }

    /// Largest height.
    pub const fn max_h(mut self, h: f32) -> Self {
        self.max_h = h;
        self
    }

    /// Takes a share of the free room.
    pub const fn grow(mut self) -> Self {
        self.grow = 1.0;
        self
    }

    /// Takes a share of all the room, whatever the content needs.
    pub const fn fill(mut self) -> Self {
        self.grow = 1.0;
        self.from_zero = true;
        self
    }

    /// Never narrower than its content asks for.
    pub const fn rigid(mut self) -> Self {
        self.shrink = 0.0;
        self
    }

    /// Children that do not fit start a new line.
    pub const fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// Where the children stand across their direction.
    pub const fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Where this box stands in its parent, instead of the parent's [`Style::align`].
    pub const fn own(mut self, align: Align) -> Self {
        self.own = Some(align);
        self
    }

    /// Where the free room goes.
    pub const fn justify(mut self, justify: Justify) -> Self {
        self.justify = justify;
        self
    }

    /// Children in the middle, both ways.
    pub const fn center(self) -> Self {
        self.align(Align::Center).justify(Justify::Center)
    }

    /// At a point of the parent, outside its row or column.
    pub const fn at(mut self, x: f32, y: f32) -> Self {
        self.at = Some((x, y));
        self
    }

    /// Over the whole parent, outside its row or column.
    pub const fn cover(mut self) -> Self {
        self.at = Some((0.0, 0.0));
        self.flags |= flag::COVER;
        self
    }

    /// Background.
    pub const fn bg(mut self, color: Color) -> Self {
        self.fill = color;
        self
    }

    /// A line around the box, one device pixel at normal scale.
    pub const fn border(mut self, color: Color) -> Self {
        self.line = color;
        self.sides = side::ALL;
        self
    }

    /// A line on the left side only.
    pub const fn line_left(mut self, color: Color) -> Self {
        self.line = color;
        self.sides |= side::LEFT;
        self
    }

    /// A line on the right side only.
    pub const fn line_right(mut self, color: Color) -> Self {
        self.line = color;
        self.sides |= side::RIGHT;
        self
    }

    /// A line on top only.
    pub const fn line_top(mut self, color: Color) -> Self {
        self.line = color;
        self.sides |= side::TOP;
        self
    }

    /// A line at the bottom only.
    pub const fn line_bottom(mut self, color: Color) -> Self {
        self.line = color;
        self.sides |= side::BOTTOM;
        self
    }

    /// Round corners.
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Dashes instead of a solid line around the box.
    pub const fn dashed(mut self) -> Self {
        self.dashed = true;
        self
    }

    /// The shadow of panels that lie over the page.
    pub const fn shadow(mut self) -> Self {
        self.shadow = true;
        self
    }

    /// Opacity of the box and everything in it.
    pub const fn fade(mut self, by: f32) -> Self {
        self.fade = by;
        self
    }

    /// The mouse pointer over the box.
    pub const fn cursor(mut self, cursor: Cursor) -> Self {
        self.cursor = cursor;
        self
    }

    const fn with(mut self, flags: u32) -> Self {
        self.flags |= flags;
        self
    }

    /// Takes the pointer; what lies below does not get it.
    pub const fn hit(self) -> Self {
        self.with(flag::HIT)
    }

    /// Can be clicked and has the hand pointer.
    pub const fn click(self) -> Self {
        self.with(flag::HIT | flag::CLICK).cursor(Cursor::Hand)
    }

    /// Can have the keyboard focus.
    pub const fn focus(self) -> Self {
        self.with(flag::HIT | flag::FOCUS)
    }

    /// Gets press, moves and release of the pointer.
    pub const fn drag(self) -> Self {
        self.with(flag::HIT | flag::DRAG)
    }

    /// Has a context menu.
    pub const fn menu(self) -> Self {
        self.with(flag::HIT | flag::MENU)
    }

    /// Cuts off what does not fit.
    pub const fn clip(self) -> Self {
        self.with(flag::CLIP)
    }

    /// Scrolls what does not fit; needs an id to remember where.
    pub const fn scroll(self) -> Self {
        self.with(flag::HIT | flag::CLIP | flag::SCROLL)
    }

    /// Is drawn anew on every pointer move over it.
    pub const fn track(self) -> Self {
        self.with(flag::HIT | flag::TRACK)
    }

    /// Out of order, with everything in it: no pointer, no focus.
    pub const fn inert(self) -> Self {
        self.with(flag::INERT)
    }

    /// Moves the window.
    pub const fn caption(self) -> Self {
        self.with(flag::HIT | flag::CAPTION)
    }

    /// Is the maximize button: Windows shows its layouts there.
    pub const fn maximize(self) -> Self {
        self.with(flag::MAXIMIZE)
    }

    /// Takes typed text.
    pub(crate) const fn edit(self) -> Self {
        self.with(flag::HIT | flag::FOCUS | flag::DRAG | flag::EDIT)
            .cursor(Cursor::Text)
    }

    /// Gets the focus when its dialog opens.
    pub const fn first(self) -> Self {
        self.with(flag::FIRST)
    }

    /// The focus ring lies inside the box.
    pub const fn ring_inside(self) -> Self {
        self.with(flag::RING_IN)
    }

    /// Shows the keyboard focus in its own way, without a ring.
    pub const fn no_ring(self) -> Self {
        self.with(flag::NO_RING)
    }

    pub(crate) const fn has(&self, flags: u32) -> bool {
        self.flags & flags != 0
    }
}
