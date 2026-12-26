//! The controls of a hardware mode, as far as it has them (ADR 0001 #25): speed, brightness, direction, colours.

use cc_core::{ColorMode, Mode, ModeCaps, ModeState, Rgb};
use cc_ui::style::Style;
use cc_ui::theme::{self, MD, RADIUS};
use cc_ui::ui::Ui;
use cc_ui::widgets::{self as w, Button};

use super::model::{direction_label, directions};
use super::parts::{field, slider_field};
use super::picker::{Picker, swatch};

/// The state of the controls that is not the mode's.
#[derive(Debug, Default)]
pub struct ModeEditor {
    /// Which of the mode's colours the picker changes.
    color: usize,
    picker: Picker,
}

impl ModeEditor {
    /// Adds the controls of `mode` in a column `w` wide. Returns a new state once something changes.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        w: f32,
        mode: &Mode,
        state: &ModeState,
        disabled: bool,
    ) -> Option<ModeState> {
        let has = |cap| mode.caps.contains(cap);
        let speed = mode.speed.as_ref().filter(|_| has(ModeCaps::SPEED));
        let brightness = mode.brightness.as_ref().filter(|_| has(ModeCaps::BRIGHTNESS));
        let ways = directions(mode);
        let colors = mode
            .colors
            .as_ref()
            .filter(|_| mode.color_mode == ColorMode::ModeSpecific);
        let mut next = state.clone();
        ui.boxed(Style::col().gap(20.0), |ui| {
            if let Some(r) = speed {
                let v = state.speed.unwrap_or(*r.start());
                if let Some(s) = slider_field(ui, "Speed", v, (*r.start(), *r.end()), "", disabled) {
                    next.speed = Some(s.value as u32);
                }
            }
            if let Some(r) = brightness {
                let v = state.brightness.unwrap_or(*r.end());
                if let Some(s) = slider_field(ui, "Brightness", v, (*r.start(), *r.end()), "", disabled) {
                    next.brightness = Some(s.value as u32);
                }
            }
            if !ways.is_empty() {
                let labels: Vec<&str> = ways.iter().map(|d| direction_label(*d)).collect();
                let now = state
                    .direction
                    .and_then(|d| ways.iter().position(|o| *o == d))
                    .unwrap_or(0);
                let to = field(ui, "Direction", "", |ui| {
                    if labels.len() <= 4 {
                        ui.boxed(Style::col().grow().min_w(0.0), |ui| {
                            w::segmented(ui, "Direction", &labels, now, disabled)
                        })
                    } else {
                        let options: Vec<_> = labels.iter().map(|l| (*l, false)).collect();
                        w::select(ui, "Direction", &options, now, None, disabled)
                    }
                });
                if let Some(d) = to.and_then(|i| ways.get(i)) {
                    next.direction = Some(*d);
                }
            }
            match (colors, mode.color_mode) {
                (Some(range), _) if *range.end() > 0 => {
                    let (least, most) = (*range.start(), *range.end());
                    field(ui, "Colours", "", |ui| {
                        ui.boxed(Style::col().grow().gap(16.0), |ui| {
                            self.colors(ui, w, &mut next.colors, (least, most), disabled);
                        });
                    });
                }
                (_, ColorMode::Random) => note(ui, "The device picks the colours in this mode."),
                (_, ColorMode::PerLed) => note(ui, "This mode uses the current LED colours."),
                _ if speed.is_none() && brightness.is_none() && ways.is_empty() => {
                    note(ui, "This mode has no settings.");
                }
                _ => {}
            }
        });
        (next != *state).then_some(next)
    }

    fn colors(
        &mut self,
        ui: &mut Ui,
        w: f32,
        colors: &mut Vec<Rgb>,
        (least, most): (usize, usize),
        disabled: bool,
    ) {
        self.color = self.color.min(colors.len().saturating_sub(1));
        ui.boxed(Style::row().wrap().gaps(12.0, 12.0), |ui| {
            for (i, c) in colors.iter().enumerate() {
                let name = format!("Colour {}", i + 1);
                if swatch(ui, i, &name, *c, RADIUS[0], i == self.color, disabled) {
                    self.color = i;
                }
            }
        });
        let (add, remove) = (colors.len() < most, colors.len() > least);
        if add || remove {
            ui.boxed(Style::row().wrap().gaps(12.0, 12.0), |ui| {
                if add && Button::new("Add colour").disabled(disabled).show(ui) {
                    colors.push(colors.last().copied().unwrap_or(Rgb::WHITE));
                    self.color = colors.len() - 1;
                }
                if remove && Button::new("Remove colour").disabled(disabled).show(ui) {
                    colors.remove(self.color);
                }
            });
        }
        if let Some(c) = colors.get_mut(self.color)
            && let Some(p) = self.picker.show(ui, w, *c, disabled)
        {
            *c = p.color;
        }
    }
}

fn note(ui: &mut Ui, text: &str) {
    ui.text_wrap(text, MD, theme::TEXT_MUTED);
}

#[cfg(test)]
mod tests {
    use cc_core::Direction;
    use cc_ui::stage::Stage;
    use cc_ui::ui::Key;

    use super::*;

    const RED: Rgb = Rgb::new(0xFF, 0, 0);

    struct App {
        editor: ModeEditor,
        mode: Mode,
        state: ModeState,
    }

    impl cc_ui::ui::View for App {
        fn view(&mut self, ui: &mut Ui) {
            if let Some(s) = self.editor.show(ui, 300.0, &self.mode, &self.state, false) {
                self.state = s;
            }
        }
    }

    fn stage(caps: ModeCaps, color_mode: ColorMode) -> Stage<App> {
        let app = App {
            editor: ModeEditor::default(),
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
        Stage::new(app, 300.0, 700.0, 1.0)
    }

    #[test]
    fn only_what_the_mode_has_is_there() {
        let s = stage(ModeCaps::SPEED, ColorMode::Random);
        assert!(s.has("Speed") && !s.has("Brightness") && !s.has("Direction") && !s.has("Colours"));
        assert!(s.has("The device picks the colours in this mode."));
        assert!(stage(ModeCaps::empty(), ColorMode::None).has("This mode has no settings."));
        assert!(stage(ModeCaps::empty(), ColorMode::PerLed).has("This mode uses the current LED colours."));
    }

    #[test]
    fn every_control_changes_its_part_of_the_state() {
        let all = ModeCaps::SPEED | ModeCaps::BRIGHTNESS | ModeCaps::DIRECTION_LR;
        let mut s = stage(all, ColorMode::ModeSpecific);
        s.click("Speed").key(Key::Home);
        s.click("Brightness").key(Key::Home);
        s.click("Right");
        let state = s.app.state.clone();
        assert_eq!(
            (state.speed, state.brightness, state.direction),
            (Some(0), Some(0), Some(Direction::Right))
        );
        assert_eq!(state.colors, [RED]);
    }

    #[test]
    fn colours_are_added_changed_and_removed_within_the_modes_limits() {
        let mut s = stage(ModeCaps::empty(), ColorMode::ModeSpecific);
        assert!(!s.has("Remove colour"));
        s.click("Add colour");
        assert_eq!(s.app.state.colors, [RED, RED], "a copy of the last one");
        assert!(!s.has("Add colour"));
        s.click("Blue");
        assert_eq!(
            s.app.state.colors,
            [RED, Rgb::new(0, 0, 0xFF)],
            "the new one is chosen"
        );
        s.click("Colour 1").click("Remove colour");
        assert_eq!(s.app.state.colors, [Rgb::new(0, 0, 0xFF)]);
    }
}
