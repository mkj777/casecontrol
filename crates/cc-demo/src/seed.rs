//! The settings and profiles a new demo folder starts with.

use std::collections::BTreeMap;

use cc_config::{DeviceSetting, Paths, Profile, ProfileStore, Settings};
use cc_core::{Direction, ModeState, Rgb};

use crate::devices::{BREATHING, WAVE, gpu_id, keyboard_id, motherboard_id, mouse_id, speakers_id};

/// Fills `paths` with sample settings and three profiles, unless it already has settings.
pub fn seed(paths: &Paths) -> Result<(), String> {
    if paths.config_file().exists() {
        return Ok(());
    }
    paths.ensure().map_err(|e| e.to_string())?;
    let store = ProfileStore::new(paths);
    for profile in [evening(), focus(), movie_night()] {
        store.save(&profile).map_err(|e| e.to_string())?;
    }
    let mut settings = Settings {
        last_profile: Some("Evening".to_owned()),
        default_color: Rgb::new(0xFF, 0x60, 0x00),
        ..Settings::default()
    };
    settings.conflicts.dont_ask = ["signalrgb", "openrgb"].map(str::to_owned).into();
    settings.save(paths).map_err(|e| e.to_string())
}

const ORANGE: Rgb = Rgb::new(0xFF, 0x60, 0x00);
const PINK: Rgb = Rgb::new(0xFF, 0x1E, 0x8C);
const PURPLE: Rgb = Rgb::new(0x80, 0x00, 0xFF);
const BLUE: Rgb = Rgb::new(0x00, 0x60, 0xFF);

fn direct(colors: Vec<Rgb>) -> DeviceSetting {
    DeviceSetting::Direct { colors }
}

/// `n` colours from `from` to `to`.
fn blend(from: Rgb, to: Rgb, n: usize) -> impl Iterator<Item = Rgb> {
    let steps = u32::try_from(n.max(2) - 1).unwrap_or(1);
    (0..u32::try_from(n).unwrap_or(0)).map(move |i| {
        let ch = |a: u8, b: u8| {
            let v = (u32::from(a) * (steps - i) + u32::from(b) * i) / steps;
            u8::try_from(v).unwrap_or(u8::MAX)
        };
        Rgb::new(ch(from.r, to.r), ch(from.g, to.g), ch(from.b, to.b))
    })
}

/// A blend over the keyboard's columns, for its 67 keys.
fn keyboard(from: Rgb, to: Rgb) -> DeviceSetting {
    let columns: Vec<Rgb> = blend(from, to, 14).collect();
    let gaps = |row: usize| match row {
        3 => &[12][..],
        4 => &[3, 9][..],
        _ => &[][..],
    };
    let mut colors = Vec::new();
    for row in 0..5 {
        colors.extend((0..14).filter(|c| !gaps(row).contains(c)).map(|c| columns[c]));
    }
    direct(colors)
}

fn motherboard(headers: Rgb, from: Rgb, to: Rgb) -> DeviceSetting {
    direct(
        [headers, headers]
            .into_iter()
            .chain(blend(from, to, 20))
            .chain(blend(to, from, 12))
            .collect(),
    )
}

fn level(percent: u8) -> DeviceSetting {
    direct(vec![Rgb::white_level(percent); 2])
}

fn evening() -> Profile {
    Profile {
        name: "Evening".to_owned(),
        devices: BTreeMap::from([
            (motherboard_id(), motherboard(ORANGE, ORANGE, PINK)),
            (keyboard_id(), keyboard(ORANGE, PURPLE)),
            (mouse_id(), direct(vec![ORANGE, PINK])),
            (speakers_id(), direct(vec![ORANGE, PINK, ORANGE, PINK])),
            (gpu_id(), level(60)),
        ]),
        brightness: BTreeMap::from([(speakers_id(), 70)]),
    }
}

fn focus() -> Profile {
    Profile {
        name: "Focus".to_owned(),
        devices: BTreeMap::from([
            (motherboard_id(), motherboard(Rgb::WHITE, Rgb::WHITE, Rgb::WHITE)),
            (keyboard_id(), keyboard(Rgb::WHITE, Rgb::WHITE)),
            (mouse_id(), direct(vec![Rgb::WHITE; 2])),
            (speakers_id(), direct(vec![Rgb::BLACK; 4])),
            (gpu_id(), level(100)),
        ]),
        brightness: BTreeMap::new(),
    }
}

fn movie_night() -> Profile {
    let breathing = ModeState {
        mode: BREATHING,
        speed: Some(1),
        brightness: Some(40),
        direction: None,
        colors: vec![BLUE; 34],
    };
    let wave = ModeState {
        mode: WAVE,
        speed: Some(2),
        brightness: Some(60),
        direction: Some(Direction::Left),
        colors: Vec::new(),
    };
    Profile {
        name: "Movie night".to_owned(),
        devices: BTreeMap::from([
            (motherboard_id(), DeviceSetting::Mode { state: breathing }),
            (keyboard_id(), keyboard(BLUE, PURPLE)),
            (mouse_id(), direct(vec![BLUE, PURPLE])),
            (speakers_id(), DeviceSetting::Mode { state: wave }),
            (gpu_id(), level(20)),
        ]),
        brightness: BTreeMap::from([(keyboard_id(), 30)]),
    }
}

#[cfg(test)]
mod tests {
    use cc_core::{DetectContext, Detected};

    use super::*;

    #[test]
    fn every_sample_profile_fits_the_sample_devices() {
        let devices: Vec<_> = crate::backends()
            .iter()
            .flat_map(|b| b.detect(&DetectContext::default()))
            .filter_map(|d| match d {
                Detected::Device(c) => Some(c.description().clone()),
                Detected::Failed { .. } => None,
            })
            .collect();
        for profile in [evening(), focus(), movie_night()] {
            for (id, setting) in &profile.devices {
                let desc = devices
                    .iter()
                    .find(|d| d.info.id == *id)
                    .unwrap_or_else(|| panic!("{id} is a sample device"));
                match setting {
                    DeviceSetting::Direct { colors } | DeviceSetting::Effect { colors, .. } => {
                        assert_eq!(colors.len(), desc.led_count(), "{}: {id}", profile.name);
                    }
                    DeviceSetting::Mode { state } => {
                        assert_eq!(desc.validate_state(state), Ok(()), "{}: {id}", profile.name);
                    }
                }
            }
        }
    }

    #[test]
    fn a_folder_is_seeded_once() {
        let dir = std::env::temp_dir().join(format!("cc-demo-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = Paths::at(&dir);
        seed(&paths).expect("seeds");
        let mut settings = Settings::load(&paths).expect("loads");
        assert_eq!(settings.last_profile.as_deref(), Some("Evening"));
        settings.frame_rate = 11;
        settings.save(&paths).expect("saves");
        seed(&paths).expect("keeps");
        assert_eq!(Settings::load(&paths).expect("loads").frame_rate, 11);
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }
}
