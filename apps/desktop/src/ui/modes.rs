//! The settings of an effect, as far as it has them (ADR 0001 #25, #50, #52): its colours, speed and direction. Its
//! colour is picked on the disc above; an effect with several colours shows them here, and the disc changes the chosen
//! one. An effect of CaseControl has the same settings on every device, a built-in one those of its device.
//!
//! The brightness bar dims an effect like everything else. An effect that was given a lower brightness of its own shows
//! that here as well, so that it can be turned up again.

use cc_core::effect::{MAX_COLORS, PALETTES};
use cc_core::{Effect, Mode, ModeCaps, ModeState, Rgb, Way};
use cc_ui::icons;
use cc_ui::style::{Align, Style};
use cc_ui::theme::{self, MD};
use cc_ui::ui::Ui;
use cc_ui::widgets::{self as w, IconButton, Slider};

use super::model::{direction_label, directions, speed_range, takes_colors};
use super::picker::{QUICK, swatch};

/// Width of the names at the left.
const NAMES: f32 = 76.0;

/// The state of the controls that is not the effect's.
#[derive(Debug, Default)]
pub struct EffectEditor {
    /// Which of the effect's colours the disc changes.
    pub color: usize,
}

/// What the ways are called.
const WAYS: [(Way, &str); 4] = [
    (Way::Right, "Right"),
    (Way::Left, "Left"),
    (Way::Out, "Out"),
    (Way::In, "In"),
];

impl EffectEditor {
    /// Adds the settings of an effect of CaseControl; those of its colours only if it is seen in `color`. Returns the new
    /// one once something changes, and whether that is the end of the change.
    pub fn show_ours(
        &mut self,
        ui: &mut Ui,
        effect: &Effect,
        color: bool,
        disabled: bool,
    ) -> Option<(Effect, bool)> {
        let kind = effect.kind;
        let mut next = effect.clone();
        let mut done = true;
        ui.boxed(Style::col().gap(6.0), |ui| {
            if color {
                line(ui, "Colours", |ui| {
                    self.colors(ui, &mut next.colors, (1, MAX_COLORS), disabled);
                });
                let mut names: Vec<_> = PALETTES.iter().map(|(name, _)| (*name, false)).collect();
                let now = PALETTES.iter().position(|(_, colors)| *colors == effect.colors);
                if now.is_none() {
                    names.push(("Own colours", true));
                }
                let now = now.unwrap_or(names.len() - 1);
                let to = line(ui, "Palette", |ui| {
                    w::select(ui, "Palette", &names, now, Align::Start, disabled)
                });
                if let Some((_, colors)) = to.and_then(|i| PALETTES.get(i)) {
                    next.colors = colors.to_vec();
                    self.color = 0;
                }
            }
            for (name, now) in [
                (Some("Speed"), &mut next.speed),
                (kind.size_name(), &mut next.size),
            ] {
                let Some(name) = name else {
                    continue;
                };
                let slide = line(ui, name, |ui| {
                    Slider {
                        name,
                        value: f32::from(*now),
                        min: 0.0,
                        max: 100.0,
                        step: 1.0,
                        disabled,
                    }
                    .show(ui, Style::row().grow())
                });
                if let Some(slide) = slide {
                    (*now, done) = (slide.value as u8, slide.done);
                }
            }
            if kind.has_way() {
                let now = WAYS.iter().position(|(way, _)| *way == effect.way).unwrap_or(0);
                if let Some(to) = choice(ui, "Direction", &WAYS.map(|w| w.1), now, disabled) {
                    next.way = WAYS[to].0;
                }
            }
            if kind.has_place() {
                let options = ["All devices", "Each device"];
                let now = usize::from(!effect.across);
                if let Some(to) = choice(ui, "Runs over", &options, now, disabled) {
                    next.across = to == 0;
                }
            }
        });
        (next != *effect || !done).then_some((next, done))
    }

    /// Adds the settings of `mode`. Returns a new state once something changes, and whether that is the end of the
    /// change.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        mode: &Mode,
        state: &ModeState,
        disabled: bool,
    ) -> Option<(ModeState, bool)> {
        let has = |cap| mode.caps.contains(cap);
        let speed = speed_range(mode);
        let brightness = mode
            .brightness
            .as_ref()
            .filter(|r| has(ModeCaps::BRIGHTNESS) && state.brightness.is_some_and(|b| b < *r.end()));
        let ways = directions(mode);
        let several = mode
            .colors
            .as_ref()
            .filter(|r| takes_colors(mode) && *r.end() > 1);
        if speed.is_none() && brightness.is_none() && ways.len() < 2 && several.is_none() {
            return None;
        }
        let mut next = state.clone();
        let mut done = true;
        ui.boxed(Style::col().gap(8.0), |ui| {
            if let Some(range) = several {
                line(ui, "Colours", |ui| {
                    self.colors(ui, &mut next.colors, (*range.start(), *range.end()), disabled);
                });
            }
            for (name, range, now) in [
                ("Speed", speed.as_ref(), &mut next.speed),
                ("Strength", brightness, &mut next.brightness),
            ] {
                let Some(range) = range else {
                    continue;
                };
                let slide = line(ui, name, |ui| {
                    Slider {
                        name,
                        value: now.unwrap_or(*range.end()) as f32,
                        min: *range.start() as f32,
                        max: *range.end() as f32,
                        step: 1.0,
                        disabled,
                    }
                    .show(ui, Style::row().grow())
                });
                if let Some(slide) = slide {
                    (*now, done) = (Some(slide.value as u32), slide.done);
                }
            }
            if ways.len() > 1 {
                let labels: Vec<&str> = ways.iter().map(|d| direction_label(*d)).collect();
                let now = state.direction.and_then(|d| ways.iter().position(|o| *o == d));
                let now = now.unwrap_or(0);
                let to = if labels.len() == 2 {
                    choice(ui, "Direction", &labels, now, disabled)
                } else {
                    let options: Vec<_> = labels.iter().map(|l| (*l, false)).collect();
                    line(ui, "Direction", |ui| {
                        w::select(ui, "Direction", &options, now, Align::Start, disabled)
                    })
                };
                if let Some(d) = to.and_then(|i| ways.get(i)) {
                    next.direction = Some(*d);
                }
            }
        });
        // the end of a drag counts, also where it changes nothing more
        (next != *state || !done).then_some((next, done))
    }

    fn colors(&mut self, ui: &mut Ui, colors: &mut Vec<Rgb>, (least, most): (usize, usize), disabled: bool) {
        self.color = self.color.min(colors.len().saturating_sub(1));
        ui.boxed(Style::row().wrap().gaps(12.0, 10.0).fill().min_w(0.0), |ui| {
            for (i, c) in colors.iter().enumerate() {
                let name = format!("Colour {}", i + 1);
                if swatch(ui, i, &name, *c, QUICK - 4.0, i == self.color, disabled) {
                    self.color = i;
                }
            }
        });
        let remove = IconButton::new("Remove colour", &icons::MINUS).tooltip(Align::End);
        if remove.disabled(disabled || colors.len() <= least.max(1)).show(ui) {
            colors.remove(self.color);
            self.color = self.color.min(colors.len().saturating_sub(1));
        }
        let add = IconButton::new("Add colour", &icons::PLUS).tooltip(Align::End);
        if add.disabled(disabled || colors.len() >= most).show(ui) {
            colors.push(colors.last().copied().unwrap_or(Rgb::WHITE));
            self.color = colors.len() - 1;
        }
    }
}

/// A name with a few options to its right.
fn choice(ui: &mut Ui, name: &str, options: &[&str], now: usize, disabled: bool) -> Option<usize> {
    line(ui, name, |ui| {
        ui.boxed(Style::col().grow().min_w(0.0), |ui| {
            w::segmented(ui, name, options, now, disabled)
        })
    })
}

/// A name with a control to its right.
pub fn line<R>(ui: &mut Ui, name: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.boxed(Style::row().gap(4.0).min_h(theme::CONTROL_SM), |ui| {
        ui.boxed(Style::row().w(NAMES).rigid(), |ui| {
            ui.text(name, MD, theme::TEXT_MUTED)
        });
        f(ui)
    })
}

#[cfg(test)]
mod tests {
    use cc_core::{ColorMode, Direction};
    use cc_ui::stage::Stage;
    use cc_ui::ui::Key;

    use super::*;

    const RED: Rgb = Rgb::new(0xFF, 0, 0);

    struct App {
        editor: EffectEditor,
        mode: Mode,
        state: ModeState,
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            if let Some((s, _)) = self.editor.show(ui, &self.mode, &self.state, false) {
                self.state = s;
            }
        }
    }

    fn stage(caps: ModeCaps, color_mode: ColorMode) -> Stage<App> {
        let app = App {
            editor: EffectEditor::default(),
            mode: Mode {
                id: 3,
                name: "Wave".into(),
                caps,
                color_mode,
                speed: Some(0..=10),
                brightness: Some(0..=4),
                colors: Some(1..=2),
            },
            state: ModeState {
                mode: 3,
                speed: Some(5),
                brightness: Some(4),
                direction: Some(Direction::Left),
                colors: vec![RED],
            },
        };
        Stage::new(app, 340.0, 700.0, 1.0)
    }

    #[test]
    fn only_what_the_effect_has_is_there() {
        let s = stage(ModeCaps::SPEED, ColorMode::Random);
        assert!(s.has("Speed") && !s.has("Strength") && !s.has("Direction") && !s.has("Colours"));
        assert_eq!(stage(ModeCaps::empty(), ColorMode::None).ui.size().1, 0.0);
    }

    #[test]
    fn every_control_changes_its_part_of_the_state() {
        let all = ModeCaps::SPEED | ModeCaps::BRIGHTNESS | ModeCaps::DIRECTION_LR;
        let mut s = stage(all, ColorMode::ModeSpecific);
        assert!(!s.has("Strength"), "the brightness bar does it");
        s.app.state.brightness = Some(1);
        s.refresh().click("Strength").key(Key::Home);
        s.click("Speed").key(Key::Home);
        s.click("Right");
        let state = s.app.state.clone();
        assert_eq!(
            (state.speed, state.brightness, state.direction),
            (Some(0), Some(0), Some(Direction::Right))
        );
        assert_eq!(state.colors, [RED]);
    }

    #[test]
    fn colours_are_added_and_removed_within_the_effects_limits() {
        let mut s = stage(ModeCaps::empty(), ColorMode::ModeSpecific);
        s.click("Remove colour");
        assert_eq!(s.app.state.colors, [RED], "it needs one");
        s.click("Add colour").click("Add colour");
        assert_eq!(
            s.app.state.colors,
            [RED, RED],
            "a copy of the last one, and no third"
        );
        assert_eq!(s.app.editor.color, 1, "the new one is chosen");
        s.click("Colour 1").click("Remove colour");
        assert_eq!(
            (s.app.state.colors.as_slice(), s.app.editor.color),
            ([RED].as_slice(), 0)
        );
    }
}
