//! Selecting LEDs (ADR 0001 #22). A selection is a set of places in the device's flat LED buffer. A click selects one
//! LED, dragging sweeps several, Ctrl adds or removes; nothing selected means the whole device.

use std::collections::BTreeSet;
use std::ops::Range;

use cc_core::Rgb;

/// Places in the LED buffer.
pub type Selection = BTreeSet<usize>;

/// A drag over LEDs. Whether it adds or removes is decided where it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sweep {
    Add,
    Remove,
}

/// A press on `leds` (one LED, or all of a zone that lights as one). Without `ctrl` they become the selection.
pub fn begin(sel: &mut Selection, leds: Range<usize>, ctrl: bool) -> Sweep {
    let sweep = if ctrl && leds.clone().next().is_some_and(|i| sel.contains(&i)) {
        Sweep::Remove
    } else {
        Sweep::Add
    };
    if !ctrl {
        sel.clear();
    }
    sweep_over(sel, leds, sweep);
    sweep
}

/// The drag passes over `leds`. Returns whether that changed the selection.
pub fn sweep_over(sel: &mut Selection, leds: Range<usize>, sweep: Sweep) -> bool {
    let before = sel.len();
    match sweep {
        Sweep::Add => sel.extend(leds),
        Sweep::Remove => sel.retain(|i| !leds.contains(i)),
    }
    sel.len() != before
}

/// A click on a zone's name: its LEDs become the selection. With `ctrl` they are added, or taken away if all of them
/// were selected.
pub fn zone(sel: &mut Selection, leds: Range<usize>, ctrl: bool) {
    if ctrl && !leds.is_empty() && leds.clone().all(|i| sel.contains(&i)) {
        sel.retain(|i| !leds.contains(i));
        return;
    }
    if !ctrl {
        sel.clear();
    }
    sel.extend(leds);
}

/// `colors` with `color` on the LEDs in `on`.
pub fn paint(colors: &[Rgb], on: &Selection, color: Rgb) -> Vec<Rgb> {
    let paint = |(i, c): (usize, &Rgb)| if on.contains(&i) { color } else { *c };
    colors.iter().enumerate().map(paint).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(all: &[usize]) -> Selection {
        all.iter().copied().collect()
    }

    #[test]
    fn a_click_selects_one_led_and_a_drag_adds() {
        let mut sel = set(&[7, 8]);
        let sweep = begin(&mut sel, 3..4, false);
        assert_eq!((sweep, &sel), (Sweep::Add, &set(&[3])));
        assert!(sweep_over(&mut sel, 4..5, sweep));
        assert!(!sweep_over(&mut sel, 4..5, sweep), "nothing new");
        assert_eq!(sel, set(&[3, 4]));
    }

    #[test]
    fn ctrl_keeps_the_rest_and_the_first_led_decides_the_direction() {
        let mut sel = set(&[1, 2, 3]);
        let sweep = begin(&mut sel, 2..3, true);
        assert_eq!((sweep, &sel), (Sweep::Remove, &set(&[1, 3])));
        sweep_over(&mut sel, 9..10, sweep);
        sweep_over(&mut sel, 3..4, sweep);
        assert_eq!(sel, set(&[1]), "it only removes");
        assert_eq!(begin(&mut sel, 5..6, true), Sweep::Add);
        assert_eq!(sel, set(&[1, 5]));
    }

    #[test]
    fn a_zone_that_lights_as_one_is_selected_as_one() {
        let mut sel = Selection::new();
        begin(&mut sel, 4..7, false);
        assert_eq!(sel, set(&[4, 5, 6]));
        assert_eq!(begin(&mut sel, 4..7, true), Sweep::Remove);
        assert!(sel.is_empty());
    }

    #[test]
    fn a_zone_name_selects_its_leds() {
        let mut sel = set(&[0]);
        zone(&mut sel, 4..7, true);
        assert_eq!(sel, set(&[0, 4, 5, 6]));
        sel.remove(&5);
        zone(&mut sel, 4..7, true);
        assert_eq!(sel, set(&[0, 4, 5, 6]), "completed, not removed");
        zone(&mut sel, 4..7, true);
        assert_eq!(sel, set(&[0]));
        zone(&mut sel, 4..7, false);
        assert_eq!(sel, set(&[4, 5, 6]));
        zone(&mut sel, 2..2, true);
        assert_eq!(sel, set(&[4, 5, 6]), "a zone without LEDs");
    }

    #[test]
    fn paint_only_touches_the_given_leds() {
        let (r, b) = (Rgb::new(0xFF, 0, 0), Rgb::BLACK);
        assert_eq!(paint(&[b, b, b], &set(&[1]), r), [b, r, b]);
        assert_eq!(paint(&[b, b], &set(&[5]), r), [b, b], "no LED there");
    }
}
