//! The connection to Home Assistant (ADR 0001 #53): every device is a lamp there, with colour, brightness and the effects
//! of CaseControl.
//!
//! It goes through an MQTT broker in the local network, as Home Assistant's MQTT integration does: CaseControl says once
//! what lamps it has ("discovery"), publishes what they show, and hears what they are to show. All of it is off until the
//! user switches it on; then there are two threads that sleep, one until the broker says something, the other until a lamp
//! changes or the next ping is due.
//!
//! This module knows lamps and MQTT, not devices: [`crate::ui`] makes the lamps and carries out the orders, on the same
//! way as a click in the panel.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use cc_config::HomeAssistant;
use cc_core::{DeviceId, EffectKind, Rgb};
use cc_mqtt::{Client, Event, Incoming, Message, Options};
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::core::Link;

/// The name of "no effect" in Home Assistant.
const NO_EFFECT: &str = "off";
/// How often the broker is asked for a sign of life.
const PING: Duration = Duration::from_secs(30);
/// Changes are published at most this often; the last one always is.
const PACE: Duration = Duration::from_millis(200);
/// How long to wait before connecting again, doubled up to the second with every failure.
const RETRY: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(60));
/// How long the end of the app waits for the goodbye.
const GOODBYE: Duration = Duration::from_millis(500);

/// What a device is in Home Assistant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lamp {
    pub id: DeviceId,
    pub name: String,
    /// It has a colour, not only a brightness.
    pub colored: bool,
    /// It can show the effects of CaseControl.
    pub plays: bool,
    /// It can be controlled now.
    pub available: bool,
    pub on: bool,
    /// In percent.
    pub brightness: u8,
    pub color: Rgb,
    pub effect: Option<EffectKind>,
}

impl Lamp {
    fn key(&self) -> String {
        key(&self.id)
    }

    fn state(&self) -> Value {
        let mut state = json!({ "state": if self.on { "ON" } else { "OFF" }, "brightness": self.brightness });
        if self.colored {
            state["color_mode"] = "rgb".into();
            state["color"] = json!({ "r": self.color.r, "g": self.color.g, "b": self.color.b });
        } else {
            state["color_mode"] = "brightness".into();
        }
        if self.plays {
            state["effect"] = self.effect.map_or(NO_EFFECT, EffectKind::name).into();
        }
        state
    }
}

/// What Home Assistant wants of a lamp. What is missing stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    pub on: Option<bool>,
    /// In percent.
    pub brightness: Option<u8>,
    pub color: Option<Rgb>,
    /// `Some(None)`: no effect.
    pub effect: Option<Option<EffectKind>>,
}

impl Order {
    /// Reads the command of a lamp with Home Assistant's JSON schema. `None` if it is not one.
    fn read(payload: &[u8]) -> Option<Self> {
        #[derive(Deserialize)]
        struct Raw {
            state: Option<String>,
            brightness: Option<f64>,
            color: Option<RawColor>,
            effect: Option<String>,
        }
        #[derive(Deserialize)]
        struct RawColor {
            r: u8,
            g: u8,
            b: u8,
        }
        let raw: Raw = serde_json::from_slice(payload).ok()?;
        let effect = match raw.effect.as_deref() {
            None => None,
            Some(NO_EFFECT) => Some(None),
            Some(name) => Some(Some(EffectKind::ALL.into_iter().find(|k| k.name() == name)?)),
        };
        Some(Self {
            on: match raw.state.as_deref() {
                None => None,
                Some("ON") => Some(true),
                Some("OFF") => Some(false),
                Some(_) => return None,
            },
            brightness: raw.brightness.map(|b| b.round().clamp(0.0, 100.0) as u8),
            color: raw.color.map(|c| Rgb::new(c.r, c.g, c.b)),
            effect,
        })
    }
}

/// How the connection is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Off,
    /// It is on, but nobody said where the broker is.
    NoAddress,
    Connecting,
    Connected,
    /// It is tried again.
    Failed(String),
}

enum Mail {
    Lamps(Vec<Lamp>),
    /// From the reading thread of the connection with this number.
    Heard(u64, Result<Event, cc_mqtt::Error>),
    /// The end; with `true` the lamps are to be removed from Home Assistant.
    Stop(Sender<()>, bool),
}

#[derive(Debug, Default)]
struct Running {
    mail: Option<Sender<Mail>>,
    /// The broker `mail` is connected to.
    address: String,
    /// What was handed over last.
    lamps: Vec<Lamp>,
    status: Arc<Mutex<Status>>,
}

/// See the module's description.
#[derive(Debug, Default)]
pub struct House(Mutex<Running>);

impl House {
    /// Connects as `to` says, or not at all. The connection there was takes its lamps along, unless the new one goes to
    /// the same broker. Does not wait for it.
    pub fn start(&self, to: &HomeAssistant, link: &Link) {
        let stays = to.enabled && self.0.lock().address == to.address.trim();
        let before = self.end(!stays);
        let mut running = self.0.lock();
        let status = match (to.enabled, to.address.trim().is_empty()) {
            (false, _) => return,
            (true, true) => Status::NoAddress,
            (true, false) => Status::Connecting,
        };
        *running.status.lock() = status.clone();
        if status == Status::NoAddress {
            return;
        }
        let (mail, inbox) = mpsc::channel();
        let connection = Connection {
            to: to.clone(),
            node: node(),
            link: link.clone(),
            status: running.status.clone(),
            mail: mail.clone(),
            count: 0,
            after: before,
        };
        let spawned = thread::Builder::new()
            .name("cc-house".to_owned())
            .spawn(move || connection.run(&inbox));
        match spawned {
            Ok(_) => {
                running.mail = Some(mail);
                running.address = to.address.trim().to_owned();
            }
            Err(err) => *running.status.lock() = Status::Failed(err.to_string()),
        }
    }

    /// Whether there is anybody to tell about the lamps.
    pub fn is_on(&self) -> bool {
        self.0.lock().mail.is_some()
    }

    /// Publishes what the lamps show, if that is new.
    pub fn show(&self, lamps: Vec<Lamp>) {
        let mut running = self.0.lock();
        if running.lamps == lamps {
            return;
        }
        if let Some(mail) = &running.mail {
            let _ = mail.send(Mail::Lamps(lamps.clone()));
            running.lamps = lamps;
        }
    }

    /// How the connection is.
    pub fn status(&self) -> Status {
        self.0.lock().status.lock().clone()
    }

    /// Says goodbye, so that the lamps are unavailable at once, or gone if they are to be `removed`. Waits a moment
    /// for it.
    pub fn stop(&self, removed: bool) {
        if let Some(wait) = self.end(removed) {
            let _ = wait.recv_timeout(GOODBYE);
        }
    }

    /// Tells the connection there is to end. The result hears when it has.
    fn end(&self, removed: bool) -> Option<Receiver<()>> {
        let mail = std::mem::take(&mut *self.0.lock()).mail?;
        let (done, wait) = mpsc::channel();
        mail.send(Mail::Stop(done, removed)).ok()?;
        Some(wait)
    }
}

struct Connection {
    to: HomeAssistant,
    node: String,
    link: Link,
    status: Arc<Mutex<Status>>,
    mail: Sender<Mail>,
    /// Counts the connections.
    count: u64,
    /// Hears when the connection before this one has ended.
    after: Option<Receiver<()>>,
}

/// Why a connection ended.
enum End {
    /// It is not wanted any more.
    Stopped(Option<Sender<()>>),
    Lost(cc_mqtt::Error),
}

impl From<cc_mqtt::Error> for End {
    fn from(err: cc_mqtt::Error) -> Self {
        Self::Lost(err)
    }
}

impl Connection {
    fn run(mut self, inbox: &Receiver<Mail>) {
        // its goodbye must not come after the greeting of this one
        if let Some(after) = self.after.take() {
            let _ = after.recv();
        }
        let mut lamps = Vec::new();
        let mut wait = RETRY.0;
        loop {
            let err = match self.connected(inbox, &mut lamps, &mut wait) {
                End::Stopped(done) => {
                    if let Some(done) = done {
                        let _ = done.send(());
                    }
                    return;
                }
                End::Lost(err) => err,
            };
            tracing::info!(%err, retry_s = wait.as_secs(), "no connection to Home Assistant's broker");
            self.say(Status::Failed(err.to_string()));
            let until = Instant::now() + wait;
            wait = (wait * 2).min(RETRY.1);
            loop {
                match inbox.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(Mail::Lamps(new)) => lamps = new,
                    Ok(Mail::Heard(..)) => {}
                    Ok(Mail::Stop(done, removed)) => {
                        if removed {
                            self.say_left_behind();
                        }
                        let _ = done.send(());
                        return;
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }

    fn say(&self, status: Status) {
        let before = std::mem::replace(&mut *self.status.lock(), status.clone());
        if before != status {
            // a panel on screen shows it
            self.link.tell(|_| {});
        }
    }

    /// Says that the lamps could not be removed.
    fn say_left_behind(&self) {
        let address = self.to.address.trim().to_owned();
        self.link.tell(move |app| app.house_left_behind(&address));
    }

    fn connected(&mut self, inbox: &Receiver<Mail>, lamps: &mut Vec<Lamp>, wait: &mut Duration) -> End {
        match self.talk(inbox, lamps, wait) {
            Ok(end) | Err(end) => end,
        }
    }

    fn talk(
        &mut self,
        inbox: &Receiver<Mail>,
        lamps: &mut Vec<Lamp>,
        wait: &mut Duration,
    ) -> Result<End, End> {
        let topics = Topics::of(&self.node);
        let status = topics.status();
        let gone = Message {
            topic: &status,
            payload: "offline",
        };
        let (mut client, incoming) = cc_mqtt::connect(&Options {
            address: &self.to.address,
            client_id: &topics.device(),
            user: &self.to.user,
            password: &self.to.password.0,
            keep_alive: PING * 3 / 2,
            will: gone,
        })?;
        self.count += 1;
        self.listen(incoming);
        client.subscribe(&topics.of_lamp("+", "set"))?;
        // what the broker kept of earlier connections
        client.subscribe(&topics.of_lamp("+", "available"))?;
        let mut sent = BTreeMap::new();
        publish(&mut client, &topics, lamps, &mut sent)?;
        client.publish(
            Message {
                payload: "online",
                ..gone
            },
            true,
        )?;
        *wait = RETRY.0;
        tracing::info!("connected to Home Assistant's broker");
        self.say(Status::Connected);

        let mut next_ping = Instant::now() + PING;
        let mut answered = true;
        // when the lamps are to be published, if they changed
        let mut due: Option<Instant> = None;
        let mut last = Instant::now();
        loop {
            let until = due.map_or(next_ping, |d| d.min(next_ping));
            match inbox.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Mail::Lamps(new)) => {
                    *lamps = new;
                    due = due.or(Some(last + PACE));
                }
                Ok(Mail::Heard(count, _)) if count != self.count => {}
                Ok(Mail::Heard(_, Err(err))) => return Err(err.into()),
                Ok(Mail::Heard(_, Ok(Event::Pong))) => answered = true,
                Ok(Mail::Heard(
                    _,
                    Ok(Event::Message {
                        topic,
                        payload,
                        retained,
                    }),
                )) => {
                    // an order the broker kept is an old one
                    if !retained && let Some(lamp) = topics.lamp_of(&topic, "set") {
                        self.order(lamps, lamp, &payload);
                    } else if retained && let Some(key) = topics.lamp_of(&topic, "available") {
                        // a lamp that is gone since then becomes unavailable, and is removed with the others
                        sent.entry(topics.of_lamp(key, "state")).or_default();
                        sent.entry(topic)
                            .or_insert_with(|| String::from_utf8_lossy(&payload).into_owned());
                        due = due.or(Some(last + PACE));
                    }
                }
                Ok(Mail::Stop(done, removed)) => {
                    let _ = client.publish(gone, true);
                    if removed {
                        // an empty message makes the broker forget the topic
                        let discovery = topics.discovery();
                        let mut failed = false;
                        // the lamps first: while they exist, Home Assistant reads an empty state as a broken one
                        for topic in [&discovery].into_iter().chain(sent.keys()).chain([&status]) {
                            failed |= client.publish(Message { topic, payload: "" }, true).is_err();
                        }
                        if failed {
                            self.say_left_behind();
                        }
                    }
                    let _ = client.disconnect();
                    return Ok(End::Stopped(Some(done)));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(End::Stopped(None)),
            }
            let now = Instant::now();
            if due.is_some_and(|d| d <= now) {
                publish(&mut client, &topics, lamps, &mut sent)?;
                (due, last) = (None, now);
            }
            if next_ping <= now {
                if !answered {
                    let silent =
                        std::io::Error::new(std::io::ErrorKind::TimedOut, "the broker does not answer");
                    return Err(End::Lost(silent.into()));
                }
                client.ping()?;
                (answered, next_ping) = (false, now + PING);
            }
        }
    }

    /// Forwards what the broker says, until the connection ends.
    fn listen(&self, mut incoming: Incoming) {
        let (mail, count) = (self.mail.clone(), self.count);
        let hear = move || {
            loop {
                let heard = incoming.next_event();
                let over = heard.is_err();
                if mail.send(Mail::Heard(count, heard)).is_err() || over {
                    return;
                }
            }
        };
        if let Err(err) = thread::Builder::new()
            .name("cc-house-hear".to_owned())
            .spawn(hear)
        {
            let _ = self.mail.send(Mail::Heard(self.count, Err(err.into())));
        }
    }

    fn order(&self, lamps: &[Lamp], lamp: &str, payload: &[u8]) {
        let Some(lamp) = lamps.iter().find(|l| l.key() == lamp) else {
            return;
        };
        let Some(order) = Order::read(payload) else {
            tracing::warn!(id = %lamp.id, "Home Assistant sent something that is no order for a lamp");
            return;
        };
        tracing::debug!(id = %lamp.id, ?order, "order from Home Assistant");
        let id = lamp.id.clone();
        self.link.tell(move |app| app.obey_house(&id, &order));
    }
}

/// Publishes what is not `sent` yet, all of it for the broker to keep.
fn publish(
    client: &mut Client,
    topics: &Topics,
    lamps: &[Lamp],
    sent: &mut BTreeMap<String, String>,
) -> Result<(), cc_mqtt::Error> {
    let mut all = Vec::new();
    // without a lamp there is nothing to announce, and those of the last time stay
    if !lamps.is_empty() {
        all.push((topics.discovery(), discovery(topics, lamps).to_string()));
    }
    for lamp in lamps {
        let available = if lamp.available { "online" } else { "offline" };
        all.push((topics.of_lamp(&lamp.key(), "state"), lamp.state().to_string()));
        all.push((topics.of_lamp(&lamp.key(), "available"), available.to_owned()));
    }
    // a lamp that is gone
    for (topic, now) in sent.iter() {
        if topic.ends_with("/available") && now == "online" && !all.iter().any(|(t, _)| t == topic) {
            all.push((topic.clone(), "offline".to_owned()));
        }
    }
    for (topic, payload) in all {
        if sent.get(&topic) != Some(&payload) {
            let message = Message {
                topic: &topic,
                payload: &payload,
            };
            client.publish(message, true)?;
            sent.insert(topic, payload);
        }
    }
    Ok(())
}

/// What Home Assistant needs to know to make the lamps, as one device.
fn discovery(topics: &Topics, lamps: &[Lamp]) -> Value {
    let effects: Vec<_> = std::iter::once(NO_EFFECT)
        .chain(EffectKind::ALL.map(EffectKind::name))
        .collect();
    let lamp = |lamp: &Lamp| {
        let key = lamp.key();
        let mut about = json!({
            "platform": "light",
            "schema": "json",
            "unique_id": format!("{}_{key}", topics.device()),
            "name": lamp.name,
            "state_topic": topics.of_lamp(&key, "state"),
            "command_topic": topics.of_lamp(&key, "set"),
            "brightness": true,
            "brightness_scale": 100,
            "supported_color_modes": [if lamp.colored { "rgb" } else { "brightness" }],
            "availability_mode": "all",
            "availability": [
                { "topic": topics.status() },
                { "topic": topics.of_lamp(&key, "available") },
            ],
        });
        if lamp.plays {
            about["effect"] = true.into();
            about["effect_list"] = json!(effects);
        }
        (key, about)
    };
    let lamps: serde_json::Map<_, _> = lamps.iter().map(lamp).collect();
    let version = env!("CARGO_PKG_VERSION");
    json!({
        "device": {
            "identifiers": [topics.device()],
            "name": "CaseControl",
            "manufacturer": "CaseControl",
            "sw_version": version,
        },
        "origin": {
            "name": "CaseControl",
            "sw_version": version,
            "support_url": "https://github.com/mkj777/CaseControl",
        },
        "components": lamps,
    })
}

/// The topics of this computer.
struct Topics {
    base: String,
}

impl Topics {
    fn of(node: &str) -> Self {
        Self {
            base: format!("casecontrol/{node}"),
        }
    }

    /// The name of this computer among all devices.
    fn device(&self) -> String {
        self.base.replace('/', "_")
    }

    fn discovery(&self) -> String {
        format!("homeassistant/device/{}/config", self.device())
    }

    fn status(&self) -> String {
        format!("{}/status", self.base)
    }

    fn of_lamp(&self, key: &str, what: &str) -> String {
        format!("{}/{key}/{what}", self.base)
    }

    /// The lamp whose topic for `what` this is.
    fn lamp_of<'a>(&self, topic: &'a str, what: &str) -> Option<&'a str> {
        let rest = topic.strip_prefix(self.base.as_str())?;
        rest.strip_prefix('/')?.strip_suffix(what)?.strip_suffix('/')
    }
}

/// The name of a device in the topics. Ids may hold serial numbers, which are nobody's business there, so it is a hash
/// (FNV-1a): the same after every start, and too short to find the id again.
pub fn key(id: &DeviceId) -> String {
    let hash = id.as_str().bytes().fold(0x811C_9DC5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    format!("lamp_{hash:08x}")
}

/// `text` with nothing but small letters, digits and `_`.
fn plain(text: &str) -> String {
    let one = |c: char| {
        if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '_'
        }
    };
    text.chars().map(one).collect()
}

/// This computer's name in the topics.
fn node() -> String {
    if crate::world::is_demo() {
        return "demo".to_owned();
    }
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    if name.is_empty() {
        "pc".to_owned()
    } else {
        plain(&name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamp() -> Lamp {
        Lamp {
            id: DeviceId::hid(0x1462, 0x7D75, Some("A 1")),
            name: "Mainboard".to_owned(),
            colored: true,
            plays: true,
            available: true,
            on: true,
            brightness: 40,
            color: Rgb::new(1, 2, 3),
            effect: Some(EffectKind::Cycle),
        }
    }

    #[test]
    fn a_lamp_says_what_it_shows() {
        assert_eq!(
            lamp().state(),
            json!({"state": "ON", "brightness": 40, "color_mode": "rgb", "color": {"r": 1, "g": 2, "b": 3},
                   "effect": "Colour cycle"})
        );
        let white = Lamp {
            colored: false,
            plays: false,
            on: false,
            ..lamp()
        };
        assert_eq!(
            white.state(),
            json!({"state": "OFF", "brightness": 40, "color_mode": "brightness"})
        );
    }

    #[test]
    fn orders() {
        let read = |text: &str| Order::read(text.as_bytes());
        assert_eq!(
            read(r#"{"state":"ON","brightness":55,"color":{"r":255,"g":0,"b":9},"transition":2}"#),
            Some(Order {
                on: Some(true),
                brightness: Some(55),
                color: Some(Rgb::new(255, 0, 9)),
                effect: None,
            })
        );
        assert_eq!(read(r#"{"state":"OFF"}"#).and_then(|o| o.on), Some(false));
        assert_eq!(read(r#"{"effect":"off"}"#).and_then(|o| o.effect), Some(None));
        assert_eq!(
            read(r#"{"effect":"Fire"}"#).and_then(|o| o.effect),
            Some(Some(EffectKind::Fire))
        );
        assert_eq!(
            read(r#"{"brightness":9999}"#).and_then(|o| o.brightness),
            Some(100)
        );
        for bad in [
            "",
            "ON",
            r#"{"state":"MAYBE"}"#,
            r#"{"effect":"Strobe"}"#,
            r#"{"color":{"r":256,"g":0,"b":0}}"#,
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn home_assistant_learns_where_to_find_a_lamp() {
        let topics = Topics::of("pc");
        let about = discovery(&topics, &[lamp()]);
        let one = &about["components"][lamp().key()];
        assert_eq!(topics.discovery(), "homeassistant/device/casecontrol_pc/config");
        assert_eq!(lamp().key(), key(&lamp().id), "it stays the same");
        assert!(!about.to_string().contains("7d75"), "{about}");
        assert_eq!(one["supported_color_modes"], json!(["rgb"]));
        assert_eq!(one["effect_list"].as_array().map(Vec::len), Some(13));
        let to = one["command_topic"].as_str().expect("a topic");
        assert_eq!(topics.lamp_of(to, "set"), Some(lamp().key().as_str()));
        assert_eq!(topics.lamp_of("casecontrol/pc2/x/set", "set"), None);
    }
}
