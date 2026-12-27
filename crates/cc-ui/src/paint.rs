//! Turns the laid out boxes into drawing steps.

use crate::canvas::Shape;
use crate::geom::{Color, IRect, Rect};
use crate::scene::{Scene, Step};
use crate::style::{Style, flag, side};
use crate::theme;
use crate::ui::{Content, Draw, Ui};

impl Ui {
    /// The drawing steps of what is on screen, for a window of `w` x `h` device pixels.
    pub fn scene(&self, w: i32, h: i32) -> Scene {
        let mut scene = Scene::new(w, h, self.scale());
        for &(root, _) in &self.roots {
            self.record(&mut scene, root, 1.0);
        }
        scene
    }

    fn line(&self, logical: f32) -> i32 {
        ((logical * self.scale()).floor() as i32).max(1)
    }

    fn record(&self, scene: &mut Scene, i: usize, fade: f32) {
        let n = &self.tree[i];
        let s = &n.style;
        let scale = self.scale();
        let (r, clip) = (n.rect.to_device(scale), n.clip.to_device(scale));
        // room for rings and shadows
        if r.grow(self.line(40.0)).intersect(clip).is_empty() {
            return;
        }
        let fade = fade * s.fade;
        if s.shadow {
            let shadow = theme::SHADOW.fade(fade);
            scene.push(
                Step::Shadow(r, (8.0 * scale).round() as i32, 12.0 * scale, shadow),
                clip,
            );
        }
        self.record_box(scene, s, r, clip, fade);
        match &n.content {
            Content::None => {}
            Content::Text { laid, color, .. } => {
                if let Some(p) = laid {
                    let [l, t, ..] = self.edges(s);
                    let (x, y) = (n.rect.x + l, n.rect.y + t);
                    if let Some((_, a, b)) = self.marked.filter(|m| m.0 == n.id && s.has(flag::SELECT)) {
                        for m in p.boxes(a.min(b), a.max(b)) {
                            let r = Rect::new(x + m.x, y + m.y, m.w, m.h).to_device(scale);
                            scene.push(Step::Shape(r, plain(theme::SELECTION, 0.0)), clip);
                        }
                    }
                    scene.push(
                        Step::Text(p.clone(), x * scale, y * scale, color.fade(fade)),
                        clip,
                    );
                }
            }
            Content::Icon(mask, color) => {
                scene.push(Step::Icon(mask.clone(), r.l - 1, r.t - 1, color.fade(fade)), clip);
            }
            Content::Image(image) => scene.push(Step::Image(image.clone(), r.l, r.t), clip),
            Content::Draw(shapes) => {
                for d in shapes {
                    if let Draw::Slider {
                        at,
                        track,
                        range,
                        thumb,
                    } = d
                    {
                        self.record_slider(scene, n.rect, clip, *at, [*track, *range, *thumb]);
                        continue;
                    }
                    let at = |a: &Rect| Rect::new(n.rect.x + a.x, n.rect.y + a.y, a.w, a.h).to_device(scale);
                    let step = match d {
                        Draw::Shape(a, radius, fill, line, stroke, dashed) => Step::Shape(
                            at(a),
                            Shape {
                                radius: radius * scale,
                                fill: fill.fade(fade),
                                line: if *line > 0.0 { self.line(*line) } else { 0 },
                                stroke: stroke.fade(fade),
                                dashed: *dashed,
                            },
                        ),
                        Draw::Disc(a) => Step::Disc(at(a), fade),
                        Draw::Band(a, radius, colors, soft) => {
                            let colors = if fade < 1.0 {
                                colors.iter().map(|c| c.fade(fade)).collect()
                            } else {
                                colors.clone()
                            };
                            Step::Band(at(a), radius * scale, colors, *soft)
                        }
                        Draw::Slider { .. } => continue,
                    };
                    scene.push(step, clip);
                }
            }
        }
        for k in Self::kids(&self.tree, i) {
            self.record(scene, k, fade);
        }
        if s.has(flag::SCROLL)
            && let Some(bar) = self.scroll_thumb(i)
        {
            let color = if self.thumb_held(n.id) {
                theme::TEXT_DISABLED
            } else {
                theme::BORDER_STRONG
            };
            scene.push(Step::Shape(bar.to_device(scale), plain(color, 99.0)), clip);
        }
        // a field shows it always: without, nobody knows where the typed text goes
        if (self.ring || s.has(flag::EDIT))
            && self.active
            && self.focus == Some(n.id)
            && !s.has(flag::NO_RING)
        {
            let (line, off) = (self.line(2.0), self.line(2.0));
            let grow = if s.has(flag::RING_IN) { 0 } else { off + line };
            let ring = Shape {
                radius: s.radius * scale + grow as f32,
                fill: Color::CLEAR,
                line,
                stroke: theme::FOCUS,
                dashed: false,
            };
            scene.push(
                Step::Shape(r.grow(grow), ring),
                clip.grow(if s.has(flag::RING_IN) { 0 } else { grow }),
            );
        }
    }

    /// A thin track, filled up to a round thumb that stays inside the box.
    fn record_slider(&self, scene: &mut Scene, r: Rect, clip: IRect, at: f32, colors: [Color; 3]) {
        let mid = r.y + r.h / 2.0;
        let x = r.x + at * (r.w - r.h);
        for (part, color) in [
            (Rect::new(r.x, mid - 2.0, r.w, 4.0), colors[0]),
            (Rect::new(r.x, mid - 2.0, x + r.h / 2.0 - r.x, 4.0), colors[1]),
            (Rect::new(x, r.y, r.h, r.h), colors[2]),
        ] {
            scene.push(
                Step::Shape(part.to_device(self.scale()), plain(color, 999.0)),
                clip,
            );
        }
    }

    fn record_box(&self, scene: &mut Scene, s: &Style, r: IRect, clip: IRect, fade: f32) {
        let line = self.line(1.0);
        let around = s.sides == side::ALL;
        if s.fill.a() > 0 || around {
            let shape = Shape {
                radius: s.radius * self.scale(),
                fill: s.fill.fade(fade),
                line: if around { line } else { 0 },
                stroke: s.line.fade(fade),
                dashed: false,
            };
            scene.push(Step::Shape(r, shape), clip);
        }
        if around {
            return;
        }
        for (bit, part) in [
            (side::LEFT, IRect::new(r.l, r.t, r.l + line, r.b)),
            (side::TOP, IRect::new(r.l, r.t, r.r, r.t + line)),
        ] {
            if s.sides & bit != 0 {
                scene.push(Step::Shape(part, plain(s.line.fade(fade), 0.0)), clip);
            }
        }
    }
}

fn plain(fill: Color, radius: f32) -> Shape {
    Shape {
        radius,
        fill,
        line: 0,
        stroke: Color::CLEAR,
        dashed: false,
    }
}
