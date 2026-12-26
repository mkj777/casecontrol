//! Gives every box its size and place.
//!
//! Widths come from outside in, heights from inside out: a box is told how wide it is and answers how high it gets.
//! What is known as a flexible box elsewhere is here: children grow into free room and shrink where there is too little.

use crate::geom::Rect;
use crate::style::{Align, Justify, Style, flag, side};
use crate::text::Wrap;
use crate::ui::{Content, Id, NIL, Place, Scroll, Ui};

/// Rounding errors smaller than this are none.
const EPS: f32 = 0.01;
/// Panels keep this distance from the window's edge.
const MARGIN: f32 = 4.0;

struct Item {
    i: usize,
    style: Style,
    /// Narrowest width.
    lo: f32,
    /// Width before growing or shrinking.
    base: f32,
    w: f32,
    h: f32,
}

/// Shares out the difference between what the children want and what there is.
fn flex(items: &mut [Item], room: f32) {
    let mut free = room - items.iter().map(|i| i.w).sum::<f32>();
    while free > EPS {
        let open = |i: &Item| i.style.grow > 0.0 && i.w < i.style.max_w;
        let total: f32 = items.iter().filter(|i| open(i)).map(|i| i.style.grow).sum();
        if total <= 0.0 {
            return;
        }
        let mut given = 0.0;
        for i in items.iter_mut().filter(|i| open(i)) {
            let add = (free * i.style.grow / total).min(i.style.max_w - i.w);
            i.w += add;
            given += add;
        }
        free -= given;
    }
    while free < -EPS {
        let open = |i: &Item| i.style.shrink > 0.0 && i.w > i.lo + EPS;
        let total: f32 = items
            .iter()
            .filter(|i| open(i))
            .map(|i| i.style.shrink * i.base)
            .sum();
        if total <= 0.0 {
            return;
        }
        let mut taken = 0.0;
        for i in items.iter_mut().filter(|i| open(i)) {
            let cut = (-free * i.style.shrink * i.base / total).min(i.w - i.lo);
            i.w -= cut;
            taken += cut;
        }
        free += taken;
    }
}

/// Where the first child starts and how much more than the gap lies between two.
fn spread(justify: Justify, free: f32, n: usize) -> (f32, f32) {
    let free = free.max(0.0);
    match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::Between => (0.0, if n > 1 { free / (n - 1) as f32 } else { 0.0 }),
    }
}

impl Ui {
    /// Room taken by padding and lines: left, top, right, bottom.
    pub(crate) fn edges(&self, s: &Style) -> [f32; 4] {
        let hair = self.hair(1.0);
        let line = |bit: u8| if s.sides & bit != 0 { hair } else { 0.0 };
        [
            s.pad[0] + line(side::LEFT),
            s.pad[1] + line(side::TOP),
            s.pad[2] + line(side::RIGHT),
            s.pad[3] + line(side::BOTTOM),
        ]
    }

    /// The narrowest width a box can have and the width it would like.
    fn natural(&mut self, i: usize) -> (f32, f32) {
        if let Some(n) = self.tree[i].natural {
            return n;
        }
        let s = self.tree[i].style;
        let (mut min, mut max) = (0.0_f32, 0.0_f32);
        if let Content::Text { text, font, wrap, .. } = &self.tree[i].content {
            let p = self.fonts.paragraph(text, *font, *wrap, 1e6);
            max = p.w;
            min = match wrap {
                Wrap::No => p.w,
                Wrap::Ellipsis => 0.0,
                Wrap::Words => p.min_w,
            };
        }
        let mut first = true;
        let mut k = self.tree[i].first;
        while k != NIL {
            if self.tree[k].style.at.is_none() {
                let (a, b) = self.natural(k);
                if s.col {
                    min = min.max(a);
                    max = max.max(b);
                } else {
                    let gap = if first { 0.0 } else { s.gap.0 };
                    min = if s.wrap { min.max(a) } else { min + a + gap };
                    max += b + gap;
                }
                first = false;
            }
            k = self.tree[k].next;
        }
        let [l, _, r, _] = self.edges(&s);
        let lo = s.min_w.unwrap_or(0.0);
        let out = match s.w {
            Some(w) => (w, w),
            None => (
                (min + l + r).max(lo).min(s.max_w),
                (max + l + r).max(lo).min(s.max_w),
            ),
        };
        self.tree[i].natural = Some(out);
        out
    }

    /// Lays out a box of the width `w`, and the height `h` if that is given. Returns its height.
    fn place(&mut self, i: usize, w: f32, h: Option<f32>) -> f32 {
        let s = self.tree[i].style;
        let [l, t, r, b] = self.edges(&s);
        let h = s.h.or(h);
        let inner_w = (w - l - r).max(0.0);
        let inner_h = h.filter(|_| !s.has(flag::SCROLL)).map(|h| (h - t - b).max(0.0));
        let content = if let Content::Text {
            text,
            font,
            wrap,
            laid,
            ..
        } = &mut self.tree[i].content
        {
            let mut p = self.fonts.paragraph(text, *font, *wrap, 1e6);
            if *wrap != Wrap::No && p.w > inner_w + EPS {
                p = self.fonts.paragraph(text, *font, *wrap, inner_w);
            }
            let h = p.h;
            *laid = Some(p);
            h
        } else if self.tree[i].first == NIL {
            0.0
        } else if s.col {
            self.place_col(i, &s, (l, t), inner_w, inner_h)
        } else {
            self.place_rows(i, &s, (l, t), inner_w, inner_h)
        };
        let asked = content + t + b;
        let own = h.unwrap_or(asked).max(s.min_h).min(s.max_h);
        if h.is_none() && own > asked + EPS && self.tree[i].first != NIL && !s.has(flag::SCROLL) {
            // higher than the content: the children are placed in the height it really has
            return self.place(i, w, Some(own));
        }
        self.tree[i].inner_h = asked;
        let mut k = self.tree[i].first;
        while k != NIL {
            let ks = self.tree[k].style;
            if let Some((x, y)) = ks.at {
                let (kw, kh) = if ks.has(flag::COVER) {
                    (w, Some(own))
                } else {
                    (self.natural(k).1, None)
                };
                let kh = self.place(k, kw, kh);
                self.tree[k].rect = Rect::new(x, y, kw, kh);
            }
            k = self.tree[k].next;
        }
        own
    }

    fn items(&mut self, i: usize) -> Vec<Item> {
        let mut out = Vec::new();
        let mut k = self.tree[i].first;
        while k != NIL {
            let style = self.tree[k].style;
            if style.at.is_none() {
                let (min, max) = self.natural(k);
                let lo = style
                    .min_w
                    .unwrap_or(if style.has(flag::CLIP) { 0.0 } else { min });
                let base = if style.from_zero { 0.0 } else { max };
                out.push(Item {
                    i: k,
                    style,
                    lo,
                    base,
                    w: base.max(lo).min(style.max_w),
                    h: 0.0,
                });
            }
            k = self.tree[k].next;
        }
        out
    }

    fn place_rows(&mut self, i: usize, s: &Style, at: (f32, f32), inner_w: f32, inner_h: Option<f32>) -> f32 {
        let mut items = self.items(i);
        let (gap, across) = s.gap;
        let (mut y, mut start) = (0.0, 0);
        while start < items.len() {
            let (mut end, mut used) = (start, 0.0);
            while end < items.len() {
                let more = items[end].w + if end > start { gap } else { 0.0 };
                if s.wrap && end > start && used + more > inner_w + EPS {
                    break;
                }
                used += more;
                end += 1;
            }
            let line = &mut items[start..end];
            let gaps = gap * (line.len() - 1) as f32;
            flex(line, inner_w - gaps);
            let mut line_h = 0.0_f32;
            for it in line.iter_mut() {
                it.h = self.place(it.i, it.w, None);
                line_h = line_h.max(it.h);
            }
            if let Some(h) = inner_h.filter(|_| !s.wrap) {
                line_h = h;
            }
            let free = inner_w - gaps - line.iter().map(|i| i.w).sum::<f32>();
            let (mut x, more) = spread(s.justify, free, line.len());
            for it in line {
                let how = it.style.own.unwrap_or(s.align);
                if how == Align::Stretch && it.style.h.is_none() && (it.h - line_h).abs() > EPS {
                    it.h = self.place(it.i, it.w, Some(line_h));
                }
                let dy = match how {
                    Align::Center => (line_h - it.h) / 2.0,
                    Align::End => line_h - it.h,
                    Align::Start | Align::Stretch => 0.0,
                };
                self.tree[it.i].rect = Rect::new(at.0 + x, at.1 + y + dy, it.w, it.h);
                x += it.w + gap + more;
            }
            y += line_h + across;
            start = end;
        }
        (y - across).max(0.0)
    }

    fn place_col(&mut self, i: usize, s: &Style, at: (f32, f32), inner_w: f32, inner_h: Option<f32>) -> f32 {
        let mut items = self.items(i);
        for it in &mut items {
            let how = it.style.own.unwrap_or(s.align);
            it.w = match it.style.w {
                Some(w) => w,
                None if how == Align::Stretch => inner_w,
                None => it.base.min(inner_w),
            };
            it.w = it.w.max(it.style.min_w.unwrap_or(0.0)).min(it.style.max_w);
            it.h = if it.style.from_zero && inner_h.is_some() {
                0.0
            } else {
                self.place(it.i, it.w, None)
            };
        }
        let gaps = s.gap.1 * items.len().saturating_sub(1) as f32;
        let mut total = gaps + items.iter().map(|i| i.h).sum::<f32>();
        let (mut y, mut more) = (0.0, 0.0);
        if let Some(h) = inner_h {
            let growing: f32 = items.iter().map(|i| i.style.grow).sum();
            let free = h - total;
            if growing > 0.0 && free > EPS {
                for it in items.iter_mut().filter(|i| i.style.grow > 0.0) {
                    it.h = self.place(it.i, it.w, Some(it.h + free * it.style.grow / growing));
                }
                total = h;
            }
            (y, more) = spread(s.justify, h - total, items.len());
        }
        let content = total;
        for it in items {
            let dx = match it.style.own.unwrap_or(s.align) {
                Align::Center => (inner_w - it.w) / 2.0,
                Align::End => inner_w - it.w,
                Align::Start | Align::Stretch => 0.0,
            };
            self.tree[it.i].rect = Rect::new(at.0 + dx, at.1 + y, it.w, it.h);
            y += it.h + s.gap.1 + more;
        }
        content
    }

    /// Turns places inside the parent into places in the window.
    fn resolve(&mut self, i: usize, x: f32, y: f32, clip: Rect) {
        let n = &mut self.tree[i];
        n.rect.x += x;
        n.rect.y += y;
        n.clip = clip;
        let (rect, style, id, inner_h) = (n.rect, n.style, n.id, n.inner_h);
        let clip = if style.has(flag::CLIP) {
            clip.intersect(rect)
        } else {
            clip
        };
        let mut top = rect.y;
        if style.has(flag::SCROLL) {
            top -= self.scroll_to_fit(id, inner_h, rect.h);
        }
        let mut k = self.tree[i].first;
        while k != NIL {
            self.resolve(k, rect.x, top, clip);
            k = self.tree[k].next;
        }
    }

    fn scroll_to_fit(&mut self, id: Id, content: f32, view: f32) -> f32 {
        let at = self.scrolls.iter().position(|s| s.0 == id).unwrap_or_else(|| {
            self.scrolls.push((id, Scroll::default()));
            self.scrolls.len() - 1
        });
        let s = &mut self.scrolls[at].1;
        s.view = view;
        s.max = (content - view).max(0.0);
        s.y = s.y.clamp(0.0, s.max);
        // whole device pixels, so that text does not change its shape while scrolling
        (s.y * self.fonts.scale()).round() / self.fonts.scale()
    }

    /// Places every box. The window gets as high as the page and the dialogs over it ask for; only while a button is
    /// held down it keeps its height, so that nothing moves under the pointer.
    pub(crate) fn lay_out(&mut self) {
        let w = self.size.0;
        let mut asked = 0.0_f32;
        for r in 0..self.roots.len() {
            if let (i, Place::Window) = self.roots[r] {
                asked = asked.max(self.place(i, w, None));
            }
        }
        // whole device pixels, like the window
        let px = self.fonts.scale();
        self.asked = (asked.min(self.most) * px - EPS).ceil() / px;
        if !self.is_pressed() || self.size.1 == 0.0 {
            self.size.1 = self.asked;
        }
        let h = self.size.1;
        let window = Rect::new(0.0, 0.0, w, h);
        for r in 0..self.roots.len() {
            let (i, place) = self.roots[r];
            let (own_w, own_h) = if let Place::Window = place {
                (w, self.place(i, w, Some(h)))
            } else {
                let own_w = self.natural(i).1.min(w - 2.0 * MARGIN);
                let own_h = self.place(i, own_w, None);
                let most = h - 2.0 * MARGIN;
                (
                    own_w,
                    if own_h > most {
                        self.place(i, own_w, Some(most))
                    } else {
                        own_h
                    },
                )
            };
            let (x, y) = match place {
                Place::Window => (0.0, 0.0),
                Place::Point(x, y) => (x, y),
                Place::Below(id, align, gap) => {
                    let a = self.rect(id).unwrap_or_default();
                    let x = if align == Align::End {
                        a.right() - own_w
                    } else {
                        a.x
                    };
                    let (below, above) = (a.bottom() + gap, a.y - gap - own_h);
                    let fits = below + own_h <= h - MARGIN || above < MARGIN;
                    (x, if fits { below } else { above })
                }
            };
            let (x, y) = if let Place::Window = place {
                (x, y)
            } else {
                (
                    x.min(w - own_w - MARGIN).max(MARGIN),
                    y.min(h - own_h - MARGIN).max(MARGIN),
                )
            };
            self.tree[i].rect = Rect::new(0.0, 0.0, own_w, own_h);
            self.resolve(i, x, y, window);
        }
    }
}
