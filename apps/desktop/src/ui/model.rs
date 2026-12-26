//! What the pages say about a device: labels, what it shows, and the state a hardware mode starts with.

use std::collections::BTreeSet;
use std::ops::Range;

use cc_config::DeviceSetting;
use cc_core::{
    ColorMode, DeviceDescription, DeviceError, DeviceKind, Direction, Mode, ModeCaps, ModeState, Rgb, family,
};
use cc_engine::{DeviceStatus, DeviceView};
use cc_ui::geom::Color;
use cc_ui::icon::Icon;
use cc_ui::{icons, theme};

/// The state of a device or zone, as an icon and a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Active,
    Released,
    Faulted,
    Hidden,
}

impl Status {
    /// Of a device that is not hidden. It counts as driven from the first colour on, before the device has it.
    pub fn of(view: &DeviceView) -> Self {
        match &view.status {
            DeviceStatus::Faulted { .. } => Self::Faulted,
            DeviceStatus::Active => Self::Active,
            DeviceStatus::Released if view.shows_colors => Self::Active,
            DeviceStatus::Released => Self::Released,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Released => "Released",
            Self::Faulted => "Faulted",
            Self::Hidden => "Hidden",
        }
    }

    pub fn icon(self) -> (&'static Icon, Color) {
        match self {
            Self::Active => (&icons::CIRCLE_CHECK, theme::TEXT),
            Self::Released => (&icons::CIRCLE_DASHED, theme::TEXT_MUTED),
            Self::Faulted => (&icons::TRIANGLE_ALERT, theme::DANGER),
            Self::Hidden => (&icons::EYE_OFF, theme::TEXT_FAINT),
        }
    }
}

/// What kind of device it is, in words.
pub fn kind_label(kind: DeviceKind) -> String {
    match kind {
        DeviceKind::Dram => "Memory".into(),
        DeviceKind::Gpu => "Graphics card".into(),
        DeviceKind::LedStrip => "LED strip".into(),
        DeviceKind::Mousemat => "Mouse mat".into(),
        DeviceKind::HeadsetStand => "Headset stand".into(),
        DeviceKind::Unknown => "Device".into(),
        other => format!("{other:?}"),
    }
}

/// The icon next to a device's name.
pub fn kind_icon(kind: DeviceKind) -> &'static Icon {
    match kind {
        DeviceKind::Motherboard => &icons::CIRCUIT_BOARD,
        DeviceKind::Dram => &icons::MEMORY_STICK,
        DeviceKind::Gpu => &icons::GPU,
        DeviceKind::Cooler => &icons::FAN,
        DeviceKind::LedStrip => &icons::RECTANGLE_ELLIPSIS,
        DeviceKind::Keyboard => &icons::KEYBOARD,
        DeviceKind::Mouse => &icons::MOUSE,
        DeviceKind::Mousemat => &icons::RECTANGLE_HORIZONTAL,
        DeviceKind::Headset => &icons::HEADSET,
        DeviceKind::HeadsetStand => &icons::HEADPHONES,
        DeviceKind::Gamepad => &icons::GAMEPAD_2,
        DeviceKind::Light => &icons::LAMP,
        DeviceKind::Speaker => &icons::SPEAKER,
        DeviceKind::Virtual => &icons::APP_WINDOW,
        DeviceKind::Storage => &icons::HARD_DRIVE,
        DeviceKind::Case => &icons::PC_CASE,
        DeviceKind::Microphone => &icons::MIC,
        DeviceKind::Accessory => &icons::PLUG,
        DeviceKind::Keypad => &icons::GRID_3X3,
        DeviceKind::Laptop => &icons::LAPTOP,
        DeviceKind::Monitor => &icons::MONITOR,
        DeviceKind::Unknown => &icons::BOX,
    }
}

/// The name of a device family.
pub fn family_label(id: &str) -> &str {
    match id {
        family::MSI_MYSTIC_LIGHT => "MSI Mystic Light",
        family::WOOTING => "Wooting",
        family::LOGITECH => "Logitech",
        family::NVIDIA_ILLUMINATION => "NVIDIA Illumination",
        other => other,
    }
}

/// Why a device could not be started.
pub fn error_label(err: &DeviceError) -> String {
    match err {
        DeviceError::Unsupported => "Not supported by this device".into(),
        DeviceError::Disconnected => "Device disconnected".into(),
        DeviceError::Timeout => "Device did not answer".into(),
        DeviceError::InvalidArgument(t) => format!("Invalid argument: {t}"),
        DeviceError::Transport(t) => format!("Transport error: {t}"),
        DeviceError::Protocol(t) => format!("Protocol error: {t}"),
        DeviceError::Faulted(t) => format!("Faulted: {t}"),
        DeviceError::Refused(t) => format!("Refused: {t}"),
    }
}

// ---- modes ------------------------------------------------------------------------------------------------------------

pub fn direction_label(d: Direction) -> &'static str {
    match d {
        Direction::Left => "Left",
        Direction::Right => "Right",
        Direction::Up => "Up",
        Direction::Down => "Down",
        Direction::Horizontal => "Horizontal",
        Direction::Vertical => "Vertical",
    }
}

/// The directions a mode accepts, always in the same order.
pub fn directions(mode: &Mode) -> Vec<Direction> {
    use Direction::{Down, Horizontal, Left, Right, Up, Vertical};
    [Left, Right, Up, Down, Horizontal, Vertical]
        .into_iter()
        .filter(|d| mode.caps.contains(d.required_cap()))
        .collect()
}

/// The modes offered next to "Static (per LED)".
pub fn hardware_modes(desc: &DeviceDescription) -> impl Iterator<Item = &Mode> {
    desc.modes.iter().filter(|m| Some(m.id) != desc.direct_mode)
}

/// Whether a mode can be written to the device's memory on request.
pub fn can_save(desc: &DeviceDescription) -> bool {
    desc.modes.iter().any(|m| m.caps.contains(ModeCaps::SAVE_MANUAL))
}

/// The hardware mode CaseControl set, if it is not direct colours.
pub fn set_mode(view: &DeviceView) -> Option<&ModeState> {
    match &view.setting {
        Some(DeviceSetting::Mode { state })
            if !view.shows_colors && Some(state.mode) != view.description.direct_mode =>
        {
            Some(state)
        }
        _ => None,
    }
}

/// Whether CaseControl ever set the device, or is about to.
pub fn is_set(view: &DeviceView) -> bool {
    view.shows_colors || view.setting.is_some()
}

/// The mode a device runs on its own. Not its direct mode, whose colours say it all.
pub fn own_mode(view: &DeviceView) -> Option<&Mode> {
    let id = view.hardware.as_ref()?.mode;
    view.description
        .mode(id)
        .filter(|m| Some(m.id) != view.description.direct_mode)
}

/// What the LEDs show: CaseControl's colours while it drives the device, the device's own while it is released.
/// `None` when that is not known; then the preview draws empty LEDs, no made-up colours.
pub fn shown_colors(view: &DeviceView) -> Option<&[Rgb]> {
    if Status::of(view) != Status::Released {
        return Some(&view.colors);
    }
    let own = view.hardware.as_ref()?;
    let per_led = view.description.mode(own.mode)?.color_mode == ColorMode::PerLed;
    (per_led && own.colors.len() == view.description.led_count()).then_some(own.colors.as_slice())
}

/// One line about what a device shows, where the preview does not say it: the name of its mode.
pub fn lighting_label(view: &DeviceView) -> Option<&str> {
    match Status::of(view) {
        Status::Active => view
            .description
            .mode(set_mode(view)?.mode)
            .map(|m| m.name.as_str()),
        Status::Released => own_mode(view).map(|m| m.name.as_str()),
        _ => None,
    }
}

/// The hardware mode a brightness change acts on; `None` for direct colours, which can always be dimmed.
pub fn dimmed_mode(view: &DeviceView) -> Option<&Mode> {
    let id = view.takeover?.mode_id?;
    view.description
        .mode(id)
        .filter(|m| Some(m.id) != view.description.direct_mode)
}

/// A valid start for `mode`: speed in the middle, full brightness, the first direction, and as few colours as it
/// allows (one if it allows any), from `seed` and then white. A mode with a colour per LED gets `leds`.
pub fn default_state(mode: &Mode, leds: &[Rgb], seed: &[Rgb]) -> ModeState {
    let has = |cap| mode.caps.contains(cap);
    let colors = match (mode.color_mode, &mode.colors) {
        (ColorMode::PerLed, _) => leds.to_vec(),
        (ColorMode::ModeSpecific, Some(range)) => {
            let n = (*range.start()).max(1).min(*range.end());
            (0..n)
                .map(|i| seed.get(i).copied().unwrap_or(Rgb::WHITE))
                .collect()
        }
        _ => Vec::new(),
    };
    ModeState {
        mode: mode.id,
        speed: mode
            .speed
            .as_ref()
            .filter(|_| has(ModeCaps::SPEED))
            .map(|r| (r.start() + r.end()).div_ceil(2)),
        brightness: mode
            .brightness
            .as_ref()
            .filter(|_| has(ModeCaps::BRIGHTNESS))
            .map(|r| *r.end()),
        direction: directions(mode).first().copied(),
        colors,
    }
}

/// The state of `mode` on the device: the one it is in, else a start that keeps a colour it shows.
pub fn state_for(view: &DeviceView, mode: &Mode) -> ModeState {
    if let Some(state) = set_mode(view).filter(|s| s.mode == mode.id) {
        return state.clone();
    }
    let seed: Vec<Rgb> = view
        .colors
        .iter()
        .copied()
        .filter(|c| *c != Rgb::BLACK)
        .take(1)
        .collect();
    default_state(mode, &view.colors, &seed)
}

// ---- zones ------------------------------------------------------------------------------------------------------------

/// The numbers of the zones whose names are in `names`.
pub fn zones_named(desc: &DeviceDescription, names: &[String]) -> BTreeSet<usize> {
    let named = |(i, z): (usize, &cc_core::Zone)| names.contains(&z.name).then_some(i);
    desc.zones.iter().enumerate().filter_map(named).collect()
}

/// The LEDs of the zones that `want` picks by their number.
pub fn leds_of(desc: &DeviceDescription, want: impl Fn(usize) -> bool) -> BTreeSet<usize> {
    let ranges = desc.zones.iter().enumerate();
    ranges
        .filter(|(i, _)| want(*i))
        .flat_map(|(_, z)| leds(desc, z))
        .collect()
}

/// The places of a zone's LEDs in the buffer, as far as there are such LEDs.
pub fn leds(desc: &DeviceDescription, zone: &cc_core::Zone) -> Range<usize> {
    let n = desc.led_count();
    zone.start.min(n)..zone.range().end.min(n)
}

#[cfg(test)]
mod tests {
    use std::ops::RangeInclusive;
    use std::sync::Arc;

    use cc_core::{Bus, DeviceId, DeviceInfo, Led, Zone, ZoneKind};
    use cc_engine::Takeover;

    use super::*;

    const RED: Rgb = Rgb::new(0xFF, 0, 0);

    fn mode(id: u32, caps: ModeCaps, color_mode: ColorMode, colors: Option<RangeInclusive<usize>>) -> Mode {
        Mode {
            id,
            name: format!("Mode {id}"),
            caps,
            color_mode,
            speed: Some(0..=5),
            brightness: Some(1..=10),
            colors,
        }
    }

    /// Two LEDs in one zone; mode 0 takes a colour per LED and is the direct one, mode 1 has everything else.
    fn view() -> DeviceView {
        let all = ModeCaps::SPEED | ModeCaps::BRIGHTNESS | ModeCaps::DIRECTION_LR | ModeCaps::DIRECTION_HV;
        DeviceView {
            description: Arc::new(DeviceDescription {
                info: DeviceInfo {
                    id: DeviceId::hid(0x1234, 1, None),
                    name: "Board".into(),
                    vendor: "Test".into(),
                    kind: DeviceKind::Motherboard,
                    bus: Bus::Hid,
                    location: String::new(),
                    serial: None,
                    firmware: None,
                },
                zones: vec![Zone {
                    name: "A".into(),
                    kind: ZoneKind::Linear,
                    start: 0,
                    len: 2,
                    resizable: None,
                    brightness_only: false,
                }],
                leds: vec![Led { name: "1".into() }, Led { name: "2".into() }],
                modes: vec![
                    mode(0, ModeCaps::PER_LED_COLOR, ColorMode::PerLed, None),
                    mode(1, all, ColorMode::ModeSpecific, Some(0..=3)),
                ],
                direct_mode: Some(0),
                keepalive: None,
            }),
            status: DeviceStatus::Released,
            setting: None,
            colors: vec![Rgb::BLACK, RED],
            shows_colors: false,
            hardware: None,
            family: family::MSI_MYSTIC_LIGHT.into(),
            brightness: 100,
            takeover: None,
        }
    }

    fn state(mode: u32, colors: Vec<Rgb>) -> ModeState {
        ModeState {
            mode,
            speed: None,
            brightness: None,
            direction: None,
            colors,
        }
    }

    #[test]
    fn a_released_device_shows_its_own_light_or_nothing_known() {
        let mut v = view();
        assert_eq!(
            (Status::of(&v), shown_colors(&v), lighting_label(&v)),
            (Status::Released, None, None)
        );
        v.hardware = Some(state(1, vec![RED]));
        assert_eq!((shown_colors(&v), lighting_label(&v)), (None, Some("Mode 1")));
        // its direct mode says it with colours, if there is one for every LED
        v.hardware = Some(state(0, vec![RED, RED]));
        assert_eq!(
            (shown_colors(&v), lighting_label(&v)),
            (Some(&[RED, RED][..]), None)
        );
        v.hardware = Some(state(0, vec![RED]));
        assert_eq!(shown_colors(&v), None);
    }

    #[test]
    fn colours_count_before_the_device_has_them() {
        let mut v = view();
        assert!(!is_set(&v));
        v.shows_colors = true;
        v.setting = Some(DeviceSetting::Mode {
            state: state(1, vec![RED]),
        });
        assert_eq!(Status::of(&v), Status::Active);
        assert_eq!(shown_colors(&v), Some(&v.colors[..]));
        assert_eq!(
            (set_mode(&v), lighting_label(&v)),
            (None, None),
            "the mode before is over"
        );
        v.status = DeviceStatus::Faulted { error: "gone".into() };
        assert_eq!(Status::of(&v), Status::Faulted);
    }

    #[test]
    fn a_driven_mode_is_named() {
        let mut v = view();
        v.status = DeviceStatus::Active;
        v.setting = Some(DeviceSetting::Mode {
            state: state(1, vec![RED]),
        });
        assert_eq!(set_mode(&v).map(|s| s.mode), Some(1));
        assert_eq!(lighting_label(&v), Some("Mode 1"));
        v.setting = Some(DeviceSetting::Mode {
            state: state(0, vec![RED, RED]),
        });
        assert_eq!(set_mode(&v), None, "the direct mode is colours");
        v.takeover = Some(Takeover { mode_id: Some(0) });
        assert_eq!(dimmed_mode(&v), None);
        v.takeover = Some(Takeover { mode_id: Some(1) });
        assert_eq!(dimmed_mode(&v).map(|m| m.id), Some(1));
    }

    #[test]
    fn a_mode_starts_with_values_it_accepts() {
        let mut v = view();
        let desc = v.description.clone();
        let m = desc.mode(1).expect("mode 1");
        let start = state_for(&v, m);
        assert_eq!(desc.validate_state(&start), Ok(()));
        assert_eq!(
            (start.speed, start.brightness, start.direction),
            (Some(3), Some(10), Some(Direction::Left))
        );
        assert_eq!(start.colors, [RED], "the first colour that is not black");
        assert_eq!(default_state(m, &[], &[]).colors, [Rgb::WHITE]);
        let direct = desc.mode(0).expect("mode 0");
        assert_eq!(state_for(&v, direct), state(0, v.colors.clone()));
        // the one it is in stays as it is
        let set = ModeState {
            speed: Some(1),
            ..start
        };
        v.setting = Some(DeviceSetting::Mode { state: set.clone() });
        assert_eq!(state_for(&v, m), set);
        let two = mode(2, ModeCaps::empty(), ColorMode::ModeSpecific, Some(2..=2));
        assert_eq!(default_state(&two, &[], &[RED]).colors, [RED, Rgb::WHITE]);
        let none = mode(2, ModeCaps::empty(), ColorMode::Random, None);
        assert_eq!(default_state(&none, &[RED], &[RED]), state(2, Vec::new()));
    }

    #[test]
    fn directions_keep_their_order() {
        let desc = view().description;
        let found = directions(desc.mode(1).expect("mode 1"));
        let words: Vec<_> = found.into_iter().map(direction_label).collect();
        assert_eq!(words, ["Left", "Right", "Horizontal", "Vertical"]);
        assert_eq!(hardware_modes(&desc).map(|m| m.id).collect::<Vec<_>>(), [1]);
        assert!(!can_save(&desc));
    }

    #[test]
    fn labels_are_words() {
        assert_eq!(kind_label(DeviceKind::Gpu), "Graphics card");
        assert_eq!(kind_label(DeviceKind::Keyboard), "Keyboard");
        assert_eq!(family_label("wooting"), "Wooting");
        assert_eq!(family_label("new_family"), "new_family");
        assert_eq!(error_label(&DeviceError::Timeout), "Device did not answer");
        assert_eq!(
            error_label(&DeviceError::Transport("pipe".into())),
            "Transport error: pipe"
        );
    }

    #[test]
    fn zones_and_their_leds() {
        let mut desc = (*view().description).clone();
        assert_eq!(
            zones_named(&desc, &["A".into(), "gone".into()]),
            BTreeSet::from([0])
        );
        assert_eq!(leds_of(&desc, |i| i == 0), BTreeSet::from([0, 1]));
        assert!(leds_of(&desc, |_| false).is_empty());
        desc.leds.pop();
        assert_eq!(leds(&desc, &desc.zones[0]), 0..1, "never past the buffer");
    }
}
