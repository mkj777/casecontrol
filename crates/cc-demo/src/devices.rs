//! The sample devices: one of every kind the drivers support.

use cc_core::{
    Backend, Bus, ColorMode, Controller, DetectContext, Detected, DeviceDescription, DeviceError, DeviceId,
    DeviceInfo, DeviceKind, HotplugHandle, HotplugSender, Led, Mode, ModeCaps, ModeState, PersistCaps,
    PersistLook, PersistOutcome, Rgb, Zone, ZoneKind, family,
};

/// Mode id of the direct mode of every sample device.
pub(crate) const DIRECT: u32 = 100;
/// Mode id of "Breathing" on the sample motherboard.
pub(crate) const BREATHING: u32 = 2;
/// Mode id of "Color Wave" on the sample speakers.
pub(crate) const WAVE: u32 = 3;

pub(crate) fn motherboard_id() -> DeviceId {
    DeviceId::hid(0x1462, 0x7D70, Some("7D7000000001"))
}

pub(crate) fn keyboard_id() -> DeviceId {
    DeviceId::hid(0x31E3, 0x1310, Some("A02B0000W000H00000"))
}

pub(crate) fn mouse_id() -> DeviceId {
    DeviceId::hid(0x046D, 0x407F, None)
}

pub(crate) fn speakers_id() -> DeviceId {
    DeviceId::hid(0x046D, 0x0A78, None)
}

pub(crate) fn gpu_id() -> DeviceId {
    DeviceId::nvapi(0x2704_10DE, 0x16FA_10DE)
}

/// One backend per device family, as the real drivers have them.
pub fn backends() -> Vec<Box<dyn Backend>> {
    vec![
        Box::new(DemoBackend {
            family: family::MSI_MYSTIC_LIGHT,
            bus: Bus::Hid,
        }),
        Box::new(DemoBackend {
            family: family::WOOTING,
            bus: Bus::Hid,
        }),
        Box::new(DemoBackend {
            family: family::LOGITECH,
            bus: Bus::Hid,
        }),
        Box::new(DemoBackend {
            family: family::NVIDIA_ILLUMINATION,
            bus: Bus::NvApi,
        }),
    ]
}

struct DemoBackend {
    family: &'static str,
    bus: Bus,
}

impl Backend for DemoBackend {
    fn name(&self) -> &'static str {
        self.family
    }

    fn bus(&self) -> Bus {
        self.bus
    }

    fn detect(&self, ctx: &DetectContext) -> Vec<Detected> {
        let mut out: Vec<Detected> = match self.family {
            family::MSI_MYSTIC_LIGHT => vec![motherboard()],
            family::WOOTING => vec![keyboard()],
            family::LOGITECH => vec![mouse(), speakers()],
            _ => vec![gpu()],
        }
        .into_iter()
        .filter(|d| !ctx.is_skipped(&d.info.id))
        .map(|desc| Detected::Device(Box::new(DemoController::new(desc)) as Box<dyn Controller>))
        .collect();
        if self.family == family::LOGITECH && !out.is_empty() {
            out.push(Detected::Failed {
                family: self.family.to_owned(),
                location: r"\\?\HID#VID_046D&PID_C547&MI_02&Col02".to_owned(),
                error: DeviceError::Timeout,
            });
        }
        out
    }

    fn subscribe_hotplug(&self, _tx: HotplugSender) -> Option<Box<dyn HotplugHandle>> {
        None
    }
}

struct DemoController {
    desc: DeviceDescription,
    saved: Vec<u8>,
}

impl DemoController {
    fn new(desc: DeviceDescription) -> Self {
        Self { desc, saved: vec![0] }
    }

    fn can_save(&self) -> bool {
        self.desc
            .modes
            .iter()
            .any(|m| m.caps.contains(ModeCaps::SAVE_MANUAL))
    }
}

impl Controller for DemoController {
    fn description(&self) -> &DeviceDescription {
        &self.desc
    }

    fn set_direct(&mut self, colors: &[Rgb]) -> Result<(), DeviceError> {
        if colors.len() == self.desc.led_count() {
            Ok(())
        } else {
            Err(DeviceError::InvalidArgument("wrong number of colours".into()))
        }
    }

    fn set_zone_direct(&mut self, _zone: usize, _colors: &[Rgb]) -> Result<(), DeviceError> {
        Ok(())
    }

    fn set_mode(&mut self, state: &ModeState) -> Result<(), DeviceError> {
        self.desc
            .validate_state(state)
            .map_err(|e| DeviceError::InvalidArgument(e.to_string()))
    }

    fn resize_zone(&mut self, zone: usize, len: usize) -> Result<(), DeviceError> {
        let Some(range) = self.desc.zones.get(zone).and_then(|z| z.resizable.clone()) else {
            return Err(DeviceError::Unsupported);
        };
        if !range.contains(&len) {
            return Err(DeviceError::InvalidArgument(format!("{len} LEDs")));
        }
        let mut lens: Vec<usize> = self.desc.zones.iter().map(|z| z.len).collect();
        lens[zone] = len;
        layout(&mut self.desc, &lens);
        Ok(())
    }

    fn release(&mut self) -> Result<(), DeviceError> {
        Ok(())
    }

    fn persist_caps(&self) -> Option<PersistCaps> {
        self.can_save().then_some(PersistCaps {
            zone_colors: true,
            hardware_modes: true,
        })
    }

    fn persist_look(
        &mut self,
        look: &PersistLook,
        last: Option<&[u8]>,
    ) -> Result<PersistOutcome, DeviceError> {
        let fingerprint = format!("{look:?}").into_bytes();
        if last == Some(fingerprint.as_slice()) {
            return Ok(PersistOutcome::Unchanged);
        }
        self.saved.clone_from(&fingerprint);
        Ok(PersistOutcome::Written { fingerprint })
    }

    fn saved_state_backup(&self) -> Option<Vec<u8>> {
        self.can_save().then(|| vec![0])
    }

    fn restore_saved_state(&mut self, backup: &[u8]) -> Result<PersistOutcome, DeviceError> {
        self.saved = backup.to_vec();
        Ok(PersistOutcome::Written {
            fingerprint: backup.to_vec(),
        })
    }
}

/// Rebuilds the LED list of the motherboard's zones for the lengths `lens`.
fn layout(desc: &mut DeviceDescription, lens: &[usize]) {
    let mut leds = Vec::new();
    for (zone, &len) in desc.zones.iter_mut().zip(lens) {
        zone.start = leds.len();
        zone.len = len;
        leds.extend((0..len).map(|n| Led {
            name: format!("{}, LED {}", zone.name, n + 1),
        }));
    }
    desc.leds = leds;
}

fn info(id: DeviceId, name: &str, vendor: &str, kind: DeviceKind, bus: Bus) -> DeviceInfo {
    DeviceInfo {
        id,
        name: name.to_owned(),
        vendor: vendor.to_owned(),
        kind,
        bus,
        location: "sample".to_owned(),
        serial: None,
        firmware: None,
    }
}

fn single(name: &str, start: usize, brightness_only: bool) -> Zone {
    Zone {
        name: name.to_owned(),
        kind: ZoneKind::Single,
        start,
        len: 1,
        resizable: None,
        brightness_only,
    }
}

fn mode(id: u32, name: &str, caps: ModeCaps, color_mode: ColorMode) -> Mode {
    let range = |cap, r| caps.contains(cap).then_some(r);
    Mode {
        id,
        name: name.to_owned(),
        caps,
        color_mode,
        speed: range(ModeCaps::SPEED, 0..=4),
        brightness: range(ModeCaps::BRIGHTNESS, 0..=100),
        colors: (color_mode == ColorMode::ModeSpecific).then_some(1..=3),
    }
}

fn direct_mode() -> Mode {
    mode(DIRECT, "Direct", ModeCaps::PER_LED_COLOR, ColorMode::PerLed)
}

fn motherboard() -> DeviceDescription {
    let zones = [
        ("JRGB1", None, 1),
        ("JRGB2", None, 1),
        ("JRAINBOW1", Some(0..=240), 20),
        ("JRAINBOW2", Some(0..=240), 12),
    ];
    let lens: Vec<usize> = zones.iter().map(|z| z.2).collect();
    let effect = ModeCaps::SPEED | ModeCaps::BRIGHTNESS | ModeCaps::SAVE_MANUAL;
    let per_led = |id, name| mode(id, name, effect | ModeCaps::PER_LED_COLOR, ColorMode::PerLed);
    let random = |id, name| mode(id, name, effect | ModeCaps::RANDOM_COLOR, ColorMode::Random);
    let mut info = info(
        motherboard_id(),
        "MSI MPG X670E CARBON WIFI",
        "MSI",
        DeviceKind::Motherboard,
        Bus::Hid,
    );
    info.firmware = Some("1.4".to_owned());
    let mut desc = DeviceDescription {
        info,
        zones: zones
            .into_iter()
            .map(|(name, resizable, len)| Zone {
                name: name.to_owned(),
                kind: if resizable.is_some() {
                    ZoneKind::Linear
                } else {
                    ZoneKind::Single
                },
                start: 0,
                len,
                resizable,
                brightness_only: false,
            })
            .collect(),
        leds: Vec::new(),
        modes: vec![
            direct_mode(),
            mode(
                1,
                "Static",
                ModeCaps::BRIGHTNESS | ModeCaps::PER_LED_COLOR | ModeCaps::SAVE_MANUAL,
                ColorMode::PerLed,
            ),
            per_led(BREATHING, "Breathing"),
            per_led(3, "Flashing"),
            per_led(4, "Meteor"),
            random(5, "Color ring"),
            per_led(6, "Color pulse"),
            random(7, "Color shift"),
            random(8, "Rainbow wave"),
            random(9, "Fire"),
        ],
        direct_mode: Some(DIRECT),
        keepalive: None,
    };
    layout(&mut desc, &lens);
    desc
}

/// The 5x14 key grid; `None` where the board has no key.
const KEYS: [[Option<&str>; 14]; 5] = [
    [
        Some("Escape"),
        Some("1"),
        Some("2"),
        Some("3"),
        Some("4"),
        Some("5"),
        Some("6"),
        Some("7"),
        Some("8"),
        Some("9"),
        Some("0"),
        Some("-"),
        Some("="),
        Some("Backspace"),
    ],
    [
        Some("Tab"),
        Some("Q"),
        Some("W"),
        Some("E"),
        Some("R"),
        Some("T"),
        Some("Y"),
        Some("U"),
        Some("I"),
        Some("O"),
        Some("P"),
        Some("["),
        Some("]"),
        Some("\\ (ANSI)"),
    ],
    [
        Some("Caps Lock"),
        Some("A"),
        Some("S"),
        Some("D"),
        Some("F"),
        Some("G"),
        Some("H"),
        Some("J"),
        Some("K"),
        Some("L"),
        Some(";"),
        Some("'"),
        Some("#"),
        Some("Enter"),
    ],
    [
        Some("Left Shift"),
        Some("\\ (ISO)"),
        Some("Z"),
        Some("X"),
        Some("C"),
        Some("V"),
        Some("B"),
        Some("N"),
        Some("M"),
        Some(","),
        Some("."),
        Some("/"),
        None,
        Some("Right Shift"),
    ],
    [
        Some("Left Control"),
        Some("Left Windows"),
        Some("Left Alt"),
        None,
        Some("Space 1"),
        Some("Space 2"),
        Some("Space"),
        Some("Space 3"),
        Some("Space 4"),
        None,
        Some("Right Alt"),
        Some("Menu"),
        Some("Right Control"),
        Some("Right Fn"),
    ],
];

fn keyboard() -> DeviceDescription {
    let mut leds = Vec::new();
    let mut map = Vec::new();
    for key in KEYS.iter().flatten() {
        map.push(key.map(|name| {
            leds.push(Led {
                name: format!("Key: {name}"),
            });
            u32::try_from(leds.len() - 1).unwrap_or(0)
        }));
    }
    DeviceDescription {
        info: info(
            keyboard_id(),
            "Wooting 60HE",
            "Wooting",
            DeviceKind::Keyboard,
            Bus::Hid,
        ),
        zones: vec![Zone {
            name: "Keyboard".to_owned(),
            kind: ZoneKind::Matrix {
                width: 14,
                height: 5,
                map,
            },
            start: 0,
            len: leds.len(),
            resizable: None,
            brightness_only: false,
        }],
        leds,
        modes: vec![direct_mode()],
        direct_mode: Some(DIRECT),
        keepalive: None,
    }
}

fn logitech(
    id: DeviceId,
    name: &str,
    kind: DeviceKind,
    zones: &[&str],
    modes: Vec<Mode>,
) -> DeviceDescription {
    DeviceDescription {
        info: info(id, name, "Logitech", kind, Bus::Hid),
        zones: zones
            .iter()
            .enumerate()
            .map(|(i, z)| single(z, i, false))
            .collect(),
        leds: zones
            .iter()
            .map(|z| Led {
                name: (*z).to_owned(),
            })
            .collect(),
        modes,
        direct_mode: Some(DIRECT),
        keepalive: None,
    }
}

fn mouse() -> DeviceDescription {
    logitech(
        mouse_id(),
        "G502 LIGHTSPEED",
        DeviceKind::Mouse,
        &["DPI", "Logo"],
        vec![
            mode(0xFF, "Off", ModeCaps::empty(), ColorMode::None),
            direct_mode(),
            mode(
                2,
                "Spectrum Cycle",
                ModeCaps::SPEED | ModeCaps::BRIGHTNESS,
                ColorMode::None,
            ),
            mode(
                3,
                "Breathing",
                ModeCaps::PER_LED_COLOR | ModeCaps::SPEED | ModeCaps::BRIGHTNESS,
                ColorMode::PerLed,
            ),
        ],
    )
}

fn speakers() -> DeviceDescription {
    let save = ModeCaps::SAVE_MANUAL;
    logitech(
        speakers_id(),
        "G560 Gaming Speaker",
        DeviceKind::Speaker,
        &["Left Front", "Right Front", "Left Rear", "Right Rear"],
        vec![
            direct_mode(),
            mode(0xFF, "Off", save, ColorMode::None),
            mode(
                2,
                "Spectrum Cycle",
                ModeCaps::SPEED | ModeCaps::BRIGHTNESS | save,
                ColorMode::None,
            ),
            mode(
                WAVE,
                "Color Wave",
                ModeCaps::SPEED
                    | ModeCaps::BRIGHTNESS
                    | ModeCaps::DIRECTION_LR
                    | ModeCaps::DIRECTION_UD
                    | save,
                ColorMode::None,
            ),
            mode(
                4,
                "Ripple",
                ModeCaps::MODE_SPECIFIC_COLOR | ModeCaps::SPEED | save,
                ColorMode::ModeSpecific,
            ),
        ],
    )
}

fn gpu() -> DeviceDescription {
    let zones = ["0 - SINGLE COLOR", "1 - SINGLE COLOR"];
    DeviceDescription {
        info: info(
            gpu_id(),
            "NVIDIA GeForce RTX 4080",
            "NVIDIA",
            DeviceKind::Gpu,
            Bus::NvApi,
        ),
        zones: zones
            .iter()
            .enumerate()
            .map(|(i, z)| single(z, i, true))
            .collect(),
        leds: zones
            .iter()
            .map(|_| Led {
                name: "Entire Zone".to_owned(),
            })
            .collect(),
        modes: vec![mode(0, "Off", ModeCaps::empty(), ColorMode::None), direct_mode()],
        direct_mode: Some(DIRECT),
        keepalive: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sample_device_is_valid() {
        let found: Vec<Detected> = backends()
            .iter()
            .flat_map(|b| b.detect(&DetectContext::default()))
            .collect();
        assert_eq!(found.len(), 6);
        for d in found {
            if let Detected::Device(c) = d {
                assert_eq!(
                    c.description().validate(),
                    Ok(()),
                    "{}",
                    c.description().info.name
                );
            }
        }
    }

    #[test]
    fn the_motherboards_headers_can_be_resized() {
        let mut c = DemoController::new(motherboard());
        assert_eq!(c.resize_zone(2, 7), Ok(()));
        assert_eq!(c.description().led_count(), 21);
        assert_eq!(c.description().validate(), Ok(()));
        assert_eq!(c.resize_zone(0, 2), Err(DeviceError::Unsupported));
        assert!(c.resize_zone(2, 241).is_err());
    }
}
