//! Profile types shared with `cc-engine`. Defined by the orchestrator; their shape is a contract between crates.

use std::collections::BTreeMap;

use cc_core::{DeviceId, Effect, ModeState, Rgb};
use serde::{Deserialize, Deserializer, Serialize};

/// What one device shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored", into = "Stored")]
pub enum DeviceSetting {
    /// Static per-LED colors in the device's direct mode. `colors.len()` was the LED count when the setting was made;
    /// on apply, a shorter buffer is padded with its last color and a longer one truncated.
    Direct {
        /// One color per LED, in the device's flat LED order.
        colors: Vec<Rgb>,
    },
    /// A hardware mode (effect) with its parameters.
    Mode {
        /// Mode id and parameters as defined by the device description.
        state: ModeState,
    },
    /// An effect CaseControl calculates itself (ADR 0001 #52).
    Effect {
        /// The still colours the device goes back to when the effect ends, as in [`DeviceSetting::Direct`].
        colors: Vec<Rgb>,
        /// The effect and its settings.
        effect: Effect,
    },
}

/// How a [`DeviceSetting`] is written. An effect is written as the still colours below it with the effect added, so that
/// versions up to 0.1.4, which know no such effects, show those colours instead of refusing the whole profile.
#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Stored {
    Direct {
        colors: Vec<Rgb>,
        #[serde(
            default,
            deserialize_with = "known_effect",
            skip_serializing_if = "Option::is_none"
        )]
        effect: Option<Effect>,
    },
    Mode {
        state: ModeState,
    },
}

/// An effect this version does not know is no reason to lose the colours.
fn known_effect<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Effect>, D::Error> {
    let value = toml::Value::deserialize(from)?;
    Ok(value
        .try_into()
        .map_err(|err| tracing::warn!(%err, "a profile has an effect this version does not know"))
        .ok())
}

impl From<Stored> for DeviceSetting {
    fn from(stored: Stored) -> Self {
        match stored {
            Stored::Direct { colors, effect: None } => Self::Direct { colors },
            Stored::Direct {
                colors,
                effect: Some(effect),
            } => Self::Effect { colors, effect },
            Stored::Mode { state } => Self::Mode { state },
        }
    }
}

impl From<DeviceSetting> for Stored {
    fn from(setting: DeviceSetting) -> Self {
        match setting {
            DeviceSetting::Direct { colors } => Self::Direct { colors, effect: None },
            DeviceSetting::Effect { colors, effect } => Self::Direct {
                colors,
                effect: Some(effect),
            },
            DeviceSetting::Mode { state } => Self::Mode { state },
        }
    }
}

/// A named set of device settings. When a profile is applied, connected devices it does not list fall back to the
/// mode they show on their own, else the fallback colour (ADR 0001 #36, #40); devices that are not connected keep
/// their entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Display name; also the basis for the file name.
    pub name: String,
    /// Setting per device.
    #[serde(default)]
    pub devices: BTreeMap<DeviceId, DeviceSetting>,
    /// Device brightness in percent (0 to 100) per device (ADR 0001 #33). A device without an entry has 100; the
    /// map is written only when it is not empty, so profiles without dimmed devices keep their old format.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub brightness: BTreeMap<DeviceId, u8>,
}

impl Profile {
    /// Device brightness of `id` in this profile: its entry clamped to 100, or 100 without one.
    pub fn brightness_of(&self, id: &DeviceId) -> u8 {
        self.brightness.get(id).map_or(100, |b| (*b).min(100))
    }
}

impl DeviceSetting {
    /// This setting adapted to a device with `led_count` LEDs.
    ///
    /// The colors of a [`DeviceSetting::Direct`] or [`DeviceSetting::Effect`] are padded with the last one or truncated
    /// to `led_count`; an empty buffer becomes all black. A [`DeviceSetting::Mode`] is returned unchanged (the device validates its colors).
    pub fn fit_to(&self, led_count: usize) -> DeviceSetting {
        let mut fitted = self.clone();
        match &mut fitted {
            DeviceSetting::Direct { colors } | DeviceSetting::Effect { colors, .. } => {
                let fill = colors.last().copied().unwrap_or(Rgb::BLACK);
                colors.resize(led_count, fill);
            }
            DeviceSetting::Mode { .. } => {}
        }
        fitted
    }
}

#[cfg(test)]
mod tests {
    use cc_core::{Direction, EffectKind};

    use super::*;

    const RED: Rgb = Rgb::new(0xFF, 0, 0);
    const GREEN: Rgb = Rgb::new(0, 0xFF, 0);

    fn direct(colors: Vec<Rgb>) -> DeviceSetting {
        DeviceSetting::Direct { colors }
    }

    fn sample() -> Profile {
        let mut devices = BTreeMap::new();
        devices.insert(
            DeviceId::hid(0x31E3, 0x1310, Some("A1B2C3")),
            direct(vec![RED, GREEN, Rgb::new(0x12, 0x34, 0x56)]),
        );
        devices.insert(
            DeviceId::nvapi(0x2C02_10DE, 0x2095_10DE),
            DeviceSetting::Mode {
                state: ModeState {
                    mode: 3,
                    speed: Some(2),
                    brightness: Some(100),
                    direction: Some(Direction::Left),
                    colors: vec![RED, GREEN],
                },
            },
        );
        devices.insert(
            DeviceId::hid(0x046D, 0x0A78, None),
            DeviceSetting::Mode {
                state: ModeState {
                    mode: 0,
                    speed: None,
                    brightness: None,
                    direction: None,
                    colors: vec![],
                },
            },
        );
        Profile {
            name: "Evening".into(),
            devices,
            brightness: BTreeMap::new(),
        }
    }

    #[test]
    fn an_effect_is_written_as_the_colours_below_it() {
        let setting = DeviceSetting::Effect {
            colors: vec![RED, GREEN],
            effect: EffectKind::Comet.start(&[GREEN]),
        };
        let text = toml::to_string(&setting).expect("written");
        assert_eq!(
            text,
            r##"kind = "direct"
colors = ["#FF0000", "#00FF00"]

[effect]
kind = "comet"
colors = ["#00FF00"]
speed = 50
size = 50
way = "right"
across = true
"##
        );
        assert_eq!(toml::from_str::<DeviceSetting>(&text).expect("read"), setting);
        assert_eq!(setting.fit_to(3).fit_to(2), setting);
        // an effect of a later version leaves the colours
        let later = text.replace("comet", "from the future");
        let read: DeviceSetting = toml::from_str(&later).expect("read");
        assert_eq!(read, direct(vec![RED, GREEN]));
    }

    /// The on-disk format of a profile. Changing this string means changing the file format users have on disk.
    const SAMPLE_TOML: &str = r##"name = "Evening"

[devices."hid:046d:0a78"]
kind = "mode"

[devices."hid:046d:0a78".state]
mode = 0
colors = []

[devices."hid:31e3:1310:A1B2C3"]
kind = "direct"
colors = ["#FF0000", "#00FF00", "#123456"]

[devices."nvapi:10de:2c02:10de:2095"]
kind = "mode"

[devices."nvapi:10de:2c02:10de:2095".state]
mode = 3
speed = 2
brightness = 100
direction = "Left"
colors = ["#FF0000", "#00FF00"]
"##;

    #[test]
    fn toml_snapshot() {
        let text = toml::to_string(&sample()).expect("serialize");
        assert_eq!(text, SAMPLE_TOML);
    }

    #[test]
    fn round_trip() {
        let p = sample();
        let text = toml::to_string(&p).expect("serialize");
        assert_eq!(toml::from_str::<Profile>(&text).expect("parse"), p);
        assert_eq!(toml::from_str::<Profile>(SAMPLE_TOML).expect("parse snapshot"), p);
    }

    #[test]
    fn brightness_round_trips_and_old_files_are_unchanged() {
        // A profile without brightness serializes exactly as before (`toml_snapshot` pins the whole text).
        assert!(
            !toml::to_string(&sample())
                .expect("serialize")
                .contains("[brightness]")
        );

        let mut p = sample();
        let dimmed = DeviceId::hid(0x31E3, 0x1310, Some("A1B2C3"));
        p.brightness.insert(dimmed.clone(), 40);
        let text = toml::to_string(&p).expect("serialize");
        assert!(
            text.contains(
                "[brightness]
\"hid:31e3:1310:A1B2C3\" = 40
"
            ),
            "{text}"
        );
        let back: Profile = toml::from_str(&text).expect("parse");
        assert_eq!(back, p);
        assert_eq!(back.brightness_of(&dimmed), 40);
        assert_eq!(back.brightness_of(&DeviceId::hid(0x046D, 0x0A78, None)), 100);

        let mut loud = sample();
        loud.brightness.insert(dimmed.clone(), 250);
        assert_eq!(loud.brightness_of(&dimmed), 100, "out-of-range values clamp");
    }

    #[test]
    fn profile_without_devices_loads() {
        let p: Profile = toml::from_str("name = \"Empty\"").expect("parse");
        assert!(p.devices.is_empty());
    }

    #[test]
    fn fit_to_pads_truncates_and_fills_black() {
        let d = direct(vec![RED, GREEN]);
        assert_eq!(d.fit_to(2), d);
        assert_eq!(d.fit_to(4), direct(vec![RED, GREEN, GREEN, GREEN]));
        assert_eq!(d.fit_to(1), direct(vec![RED]));
        assert_eq!(d.fit_to(0), direct(vec![]));
        assert_eq!(direct(vec![]).fit_to(3), direct(vec![Rgb::BLACK; 3]));
    }

    #[test]
    fn fit_to_leaves_modes_alone() {
        let p = sample();
        for setting in p.devices.values() {
            if let DeviceSetting::Mode { .. } = setting {
                assert_eq!(&setting.fit_to(1), setting);
            }
        }
    }
}
