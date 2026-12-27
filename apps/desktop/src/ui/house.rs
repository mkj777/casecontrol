//! The devices as lamps of Home Assistant (ADR 0001 #53, [`crate::house`]): what they show, and what they are asked to
//! show. An order takes the way of a click in the panel, so it can be undone, and what is left alone stays alone.

use cc_core::{DeviceId, Effect, EffectKind, Rgb};

use super::App;
use super::changes::Wish;
use super::facts::Facts;
use super::model::Status;
use crate::house::{Lamp, Order};

impl App {
    /// Connects to Home Assistant as the settings say.
    pub(super) fn start_house(&mut self) {
        let to = self.core.state.settings().home_assistant.clone();
        self.core.house.start(&to, self.core.link());
        self.tell_house();
    }

    /// Tells Home Assistant what the devices show, if somebody listens and it changed.
    pub(super) fn tell_house(&mut self) {
        // before the first look is over, devices only seem to be missing
        if self.found && self.core.house.is_on() {
            let dark = self.devices.lighting.master_brightness == 0;
            let all = self.all_facts();
            let ours = all.iter().filter(|f| f.status != Status::Hidden);
            self.core.house.show(ours.map(|f| lamp(f, dark)).collect());
        }
    }

    /// Home Assistant is off or elsewhere now, but the broker at `address` could not be told.
    pub fn house_left_behind(&mut self, address: &str) {
        self.error = Some(format!(
            "The broker at {address} could not be reached, so lamps of this computer may still be in Home Assistant."
        ));
    }

    fn facts_for(&self, id: &DeviceId) -> Option<Facts> {
        self.all_facts().into_iter().find(|f| f.id() == id && !f.locked())
    }

    /// Does what Home Assistant asks of a device.
    pub fn obey_house(&mut self, id: &DeviceId, order: &Order) {
        self.read_devices();
        let Some(f) = self.facts_for(id) else {
            return;
        };
        if order.on == Some(false) || order.brightness == Some(0) {
            return self.switch_device(&f, false);
        }
        let lit = f.is_on() && self.devices.lighting.master_brightness > 0;
        if lit {
            self.remember(true);
        } else {
            self.switch_device(&f, true);
        }
        let wish = self.facts_for(id).and_then(|f| match order.effect {
            Some(Some(kind)) => effect(&f, kind, order.color).map(Wish::Effect),
            Some(None) => match order.color {
                Some(color) => f.lit(color),
                None => f.stilled(),
            },
            None => f.recolored(order.color?),
        });
        if let Some(wish) = wish {
            self.ask(id, wish);
        }
        if let Some(percent) = order.brightness
            && let Some(f) = self.facts_for(id).filter(|f| f.fixed_brightness().is_empty())
        {
            // as the panel's bar does it
            if f.dims_only_directly()
                && let Some(wish) = f.stilled()
            {
                self.ask(id, wish);
            }
            self.dim(Some(id), percent, true);
            if let Some(wish) = self.facts_for(id).and_then(|f| f.levelled()) {
                self.ask(id, wish);
            }
        }
    }
}

/// The effect to ask for so that the device shows `kind`; `None` if it cannot, or already does as asked.
fn effect(f: &Facts, kind: EffectKind, color: Option<Rgb>) -> Option<Effect> {
    if !f.can_play() {
        return None;
    }
    let before = f.plays();
    if let Some(running) = before.filter(|e| e.kind == kind) {
        // a scene repeats the colour that was reported; that is no new one
        let color = color.filter(|c| *c != reported(f))?;
        return Some(Effect {
            colors: vec![color],
            ..running.clone()
        });
    }
    let shown = color.map_or_else(|| f.shown(), |c| vec![c]);
    let mut effect = kind.start(&shown);
    // as in the panel: one device alone does not wait for the others
    effect.across = before.is_some_and(|e| e.across);
    effect.way = before.map_or(effect.way, |e| e.way);
    Some(effect)
}

/// The one colour Home Assistant is told.
fn reported(f: &Facts) -> Rgb {
    f.shown()
        .into_iter()
        .find(|c| *c != Rgb::BLACK)
        .unwrap_or(Rgb::WHITE)
}

fn lamp(f: &Facts, dark: bool) -> Lamp {
    Lamp {
        id: f.id().clone(),
        name: f.name.clone(),
        colored: !f.only_fixed,
        plays: f.can_play(),
        available: !f.locked(),
        on: f.is_on() && !dark,
        brightness: f.percent(),
        color: reported(f),
        effect: f.plays().map(|e| e.kind),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    use cc_config::HomeAssistant;
    use cc_core::{DeviceKind, EffectKind};

    use super::*;
    use crate::house::Status as Connection;
    use crate::ui::tests::app;

    const RED: Rgb = Rgb::new(255, 0, 0);

    fn of(app: &App, kind: DeviceKind) -> Lamp {
        let all = app.all_facts();
        let one = all.iter().find(|f| f.desc().info.kind == kind);
        lamp(one.expect("a sample device"), false)
    }

    fn order(app: &mut App, kind: DeviceKind, order: Order) -> Lamp {
        let id = of(app, kind).id;
        app.obey_house(&id, &order);
        app.hear();
        app.read_devices();
        of(app, kind)
    }

    fn color(color: Rgb) -> Order {
        Order {
            on: Some(true),
            color: Some(color),
            ..Order::default()
        }
    }

    #[test]
    fn orders_do_what_the_panel_does() {
        let mut app = app();
        let board = DeviceKind::Motherboard;
        let before = of(&app, DeviceKind::Keyboard);

        let red = order(&mut app, board, color(RED));
        assert_eq!((red.on, red.color, red.effect), (true, RED, None));
        let off = Order {
            on: Some(false),
            ..Order::default()
        };
        assert!(!order(&mut app, board, off.clone()).on);
        let on = Order {
            on: Some(true),
            ..Order::default()
        };
        assert_eq!(order(&mut app, board, on), red, "it comes back as it was");

        let fire = Order {
            effect: Some(Some(EffectKind::Fire)),
            brightness: Some(30),
            ..Order::default()
        };
        let fire = order(&mut app, board, fire);
        assert_eq!((fire.effect, fire.brightness), (Some(EffectKind::Fire), 30));
        let still = Order {
            effect: Some(None),
            ..Order::default()
        };
        assert_eq!(order(&mut app, board, still).effect, None);
        assert_eq!(
            of(&app, DeviceKind::Keyboard),
            before,
            "the others stay as they were"
        );
        assert!(app.can_undo());

        // white lamps have a level and no colour
        let gpu = order(
            &mut app,
            DeviceKind::Gpu,
            Order {
                brightness: Some(40),
                ..Order::default()
            },
        );
        assert_eq!((gpu.colored, gpu.brightness, gpu.on), (false, 40, true));

        // an order is to be seen, also when everything is off
        app.dim(None, 0, true);
        order(&mut app, board, color(RED));
        assert!(app.devices.lighting.master_brightness > 0);
    }

    #[test]
    fn what_is_left_alone_stays_alone() {
        let mut app = app();
        let id = of(&app, DeviceKind::Mouse).id;
        crate::commands::set_device_hidden(&app.core.state, &id, true).expect("hidden");
        app.read_devices();
        let before = of(&app, DeviceKind::Mouse);
        assert!(!before.available);
        assert_eq!(order(&mut app, DeviceKind::Mouse, color(RED)), before);
    }

    /// Reads what the app sends until all of `until` was in it.
    fn read_until(stream: &mut TcpStream, until: &[&str]) {
        let (mut all, mut some) = (Vec::new(), [0; 4096]);
        loop {
            let text = String::from_utf8_lossy(&all).into_owned();
            if until.iter().all(|u| text.contains(u)) {
                return;
            }
            let n = stream
                .read(&mut some)
                .unwrap_or_else(|e| panic!("no {until:?} in {text:?}: {e}"));
            assert!(n > 0, "the connection ended without {until:?}: {text:?}");
            all.extend(&some[..n]);
        }
    }

    #[test]
    fn a_lamp_is_announced_and_can_be_switched_through_the_broker() {
        let broker = TcpListener::bind("127.0.0.1:0").expect("a port");
        let mut app = app();
        let to = HomeAssistant {
            enabled: true,
            address: broker.local_addr().expect("its address").to_string(),
            ..HomeAssistant::default()
        };
        crate::commands::set_home_assistant(&app.core.state, to).expect("saved");
        app.start_house();
        let (mut stream, _) = broker.accept().expect("the app");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a timeout");
        stream.write_all(&[0x20, 2, 0, 0]).expect("welcome");
        read_until(
            &mut stream,
            &[
                "demo/statusonline",
                "homeassistant/device/casecontrol_demo/config",
            ],
        );

        let lamp = of(&app, DeviceKind::Keyboard);
        let topic = format!("casecontrol/demo/{}/set", crate::house::key(&lamp.id));
        let mut packet = vec![0x30, 0, 0, topic.len() as u8];
        packet.extend(topic.bytes());
        packet.extend(br#"{"state":"OFF"}"#);
        packet[1] = (packet.len() - 2) as u8;
        stream.write_all(&packet).expect("an order");
        let start = Instant::now();
        while of(&app, DeviceKind::Keyboard).on {
            assert!(start.elapsed() < Duration::from_secs(10), "nothing happened");
            std::thread::sleep(Duration::from_millis(5));
            app.hear();
        }
        app.tell_house();
        read_until(&mut stream, &[r#""state":"OFF""#]);
        // a device that is left alone is no lamp any more
        crate::commands::set_device_hidden(&app.core.state, &lamp.id, true).expect("hidden");
        app.read_devices();
        app.tell_house();
        read_until(&mut stream, &["/availableoffline"]);
        assert_eq!(app.core.house.status(), Connection::Connected);
        app.core.house.stop(false);
        read_until(&mut stream, &["demo/statusoffline"]);
        assert_eq!(app.core.house.status(), Connection::Off);
    }
}
