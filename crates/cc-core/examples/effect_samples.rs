//! Prints what the effects show on a small sample device, for the website: it calculates the same effects in the browser
//! and checks itself against this.
//!
//! `cargo run -p cc-core --example effect_samples > apps/website/tests/unit/effects.json`

use std::time::{Duration, Instant};

use cc_core::effect::{EffectKind, PALETTES, Play};
use cc_core::{Bus, DeviceDescription, DeviceId, DeviceInfo, DeviceKind, Led, Rgb, Zone, ZoneKind};
use serde_json::json;

fn main() {
    let zone = |name: &str, kind, start, len| Zone {
        name: name.to_owned(),
        kind,
        start,
        len,
        resizable: None,
        brightness_only: false,
    };
    let id = DeviceId::hid(1, 2, None);
    let desc = DeviceDescription {
        info: DeviceInfo {
            id: id.clone(),
            name: "Sample".to_owned(),
            vendor: "Sample".to_owned(),
            kind: DeviceKind::Motherboard,
            bus: Bus::Hid,
            location: String::new(),
            serial: None,
            firmware: None,
        },
        zones: vec![
            zone("Strip", ZoneKind::Linear, 0, 12),
            zone("Board", ZoneKind::Single, 12, 1),
        ],
        leds: (0..13).map(|n| Led { name: n.to_string() }).collect(),
        modes: Vec::new(),
        direct_mode: None,
        keepalive: None,
    };
    let hex = |colors: Vec<Rgb>| -> Vec<String> {
        colors
            .iter()
            .map(|c| format!("#{:02X}{:02X}{:02X}", c.r, c.g, c.b))
            .collect()
    };
    let effects: Vec<_> = EffectKind::ALL
        .into_iter()
        .enumerate()
        .map(|(i, kind)| {
            let mut effect = kind.start(&[Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)]);
            effect.speed = [50, 30, 100][i % 3];
            let speed = effect.speed;
            let start = Instant::now();
            let play = Play::new(effect, &desc, |_| false, (0.0, 1.0), start);
            let pictures: Vec<_> = [0, 700, 1900, 3300, 12_100, 61_700]
                .into_iter()
                .map(|ms| {
                    let leds = hex(play.colors(start + Duration::from_millis(ms), 1.0));
                    json!({ "seconds": ms as f64 / 1000.0, "leds": leds })
                })
                .collect();
            json!({ "kind": kind, "speed": speed, "pictures": pictures, "still": hex(play.still(1.0)) })
        })
        .collect();
    let palettes: Vec<_> = PALETTES.iter().map(|(name, _)| name).collect();
    let all = json!({ "device": id.as_str(), "palettes": palettes, "effects": effects });
    println!("{}", serde_json::to_string_pretty(&all).unwrap_or_default());
}
