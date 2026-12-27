//! As much of MQTT 3.1.1 as CaseControl needs for Home Assistant (ADR 0001 #53): sign in with a last will, publish and
//! subscribe with QoS 0, ping. No TLS, so [`connect`] only goes to addresses in the local network.
//!
//! [`connect`] gives two halves: the [`Client`] writes, the [`Incoming`] blocks its thread until the broker says
//! something. When the client is dropped the connection ends and so does the other half.

use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Port of a broker whose address names none.
pub const DEFAULT_PORT: u16 = 1883;
/// How long connecting, signing in and every write may take.
const TIMEOUT: Duration = Duration::from_secs(5);
/// Longest packet that is read; what Home Assistant sends is far shorter.
const MAX_PACKET: usize = 64 * 1024;

/// What went wrong with the connection.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The address is not one, or the name is not known in this network.
    #[error("the address is not known")]
    Address,
    /// The address is outside of the local network.
    #[error("the connection is not encrypted, so the broker has to be in your own network")]
    NotLocal,
    /// The network or the other side.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The broker does not take this user and password.
    #[error("the broker does not accept the user name or password")]
    SignIn,
    /// The broker refused the connection for another reason.
    #[error("the broker refused the connection (code {0})")]
    Refused(u8),
    /// The other side does not speak MQTT as expected.
    #[error("unexpected answer from the broker")]
    Protocol,
}

/// A message and what it is about.
#[derive(Debug, Clone, Copy)]
pub struct Message<'a> {
    /// Its topic.
    pub topic: &'a str,
    /// Its content.
    pub payload: &'a str,
}

/// How to sign in.
#[derive(Clone, Copy)]
pub struct Options<'a> {
    /// `host` or `host:port`.
    pub address: &'a str,
    /// Tells this client from every other one at the broker.
    pub client_id: &'a str,
    /// Empty: no user.
    pub user: &'a str,
    /// Its password.
    pub password: &'a str,
    /// The broker ends the connection when it hears nothing for one and a half times this long.
    pub keep_alive: Duration,
    /// What the broker publishes (retained) when the connection is lost.
    pub will: Message<'a>,
}

impl std::fmt::Debug for Options<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("address", &self.address)
            .field("client_id", &self.client_id)
            .finish_non_exhaustive()
    }
}

/// What the broker said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A message for a subscription.
    Message {
        /// Its topic.
        topic: String,
        /// Its content.
        payload: Vec<u8>,
        /// It was kept by the broker and is not new.
        retained: bool,
    },
    /// The answer to [`Client::ping`].
    Pong,
}

/// The writing half.
#[derive(Debug)]
pub struct Client(TcpStream);

/// The reading half.
#[derive(Debug)]
pub struct Incoming(TcpStream);

/// Splits `host`, `host:port`, `[v6]` or `[v6]:port`.
fn host_and_port(address: &str) -> Result<(&str, u16), Error> {
    let address = address.trim();
    let (host, port) = match address.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') || host.ends_with(']') => {
            (host, port.parse().map_err(|_| Error::Address)?)
        }
        _ => (address, DEFAULT_PORT),
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host.is_empty() {
        return Err(Error::Address);
    }
    Ok((host, port))
}

/// Whether nothing on the way to `ip` is outside of the local network.
fn is_local(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Connects and signs in. Takes up to some seconds.
pub fn connect(with: &Options<'_>) -> Result<(Client, Incoming), Error> {
    let mut last = Error::Address;
    let addresses = host_and_port(with.address)?
        .to_socket_addrs()
        .map_err(|_| Error::Address)?;
    for address in addresses {
        if !is_local(address.ip()) {
            // another address of the same name may be a local one
            if matches!(last, Error::Address) {
                last = Error::NotLocal;
            }
            continue;
        }
        match TcpStream::connect_timeout(&address, TIMEOUT) {
            Ok(stream) => return sign_in(stream, with),
            Err(err) => last = err.into(),
        }
    }
    Err(last)
}

fn sign_in(mut stream: TcpStream, with: &Options<'_>) -> Result<(Client, Incoming), Error> {
    stream.set_nodelay(true)?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    stream.set_read_timeout(Some(TIMEOUT))?;

    // clean session, retained will, and the user if there is one
    let user = !with.user.is_empty();
    let flags = 0b0010_0110 | if user { 0b1100_0000 } else { 0 };
    let keep_alive = u16::try_from(with.keep_alive.as_secs()).unwrap_or(u16::MAX);
    let mut body = Vec::new();
    text(&mut body, "MQTT")?;
    body.extend([4, flags]);
    body.extend(keep_alive.to_be_bytes());
    text(&mut body, with.client_id)?;
    text(&mut body, with.will.topic)?;
    text(&mut body, with.will.payload)?;
    if user {
        text(&mut body, with.user)?;
        text(&mut body, with.password)?;
    }
    stream.write_all(&packet(0x10, &body)?)?;

    match read_packet(&mut stream)? {
        (0x20, answer) => match answer.as_slice() {
            [_, 0] => {}
            [_, 4 | 5] => return Err(Error::SignIn),
            [_, code] => return Err(Error::Refused(*code)),
            _ => return Err(Error::Protocol),
        },
        _ => return Err(Error::Protocol),
    }
    // from here on silence is normal; a dead connection shows by the ping
    stream.set_read_timeout(None)?;
    let incoming = stream.try_clone()?;
    Ok((Client(stream), Incoming(incoming)))
}

impl Client {
    /// Publishes a message; a `retained` one is kept by the broker for everybody who comes later.
    pub fn publish(&mut self, message: Message<'_>, retained: bool) -> Result<(), Error> {
        let mut body = Vec::new();
        text(&mut body, message.topic)?;
        body.extend(message.payload.as_bytes());
        Ok(self.0.write_all(&packet(0x30 | u8::from(retained), &body)?)?)
    }

    /// Asks for the messages of a topic.
    pub fn subscribe(&mut self, topic: &str) -> Result<(), Error> {
        let mut body = vec![0, 1];
        text(&mut body, topic)?;
        body.push(0);
        Ok(self.0.write_all(&packet(0x82, &body)?)?)
    }

    /// Asks the broker for a sign of life ([`Event::Pong`]).
    pub fn ping(&mut self) -> Result<(), Error> {
        Ok(self.0.write_all(&[0xC0, 0])?)
    }

    /// Says goodbye: the broker does not publish the last will.
    pub fn disconnect(mut self) -> Result<(), Error> {
        Ok(self.0.write_all(&[0xE0, 0])?)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Incoming {
    /// Waits for what the broker says next.
    pub fn next_event(&mut self) -> Result<Event, Error> {
        loop {
            let (kind, body) = read_packet(&mut self.0)?;
            match kind >> 4 {
                3 => return message(kind, &body),
                13 => return Ok(Event::Pong),
                // the answer to a subscription
                9 if body.last().is_some_and(|code| *code >= 0x80) => return Err(Error::Refused(0x80)),
                9 => {}
                _ => return Err(Error::Protocol),
            }
        }
    }
}

fn message(kind: u8, body: &[u8]) -> Result<Event, Error> {
    let (len, rest) = body.split_first_chunk::<2>().ok_or(Error::Protocol)?;
    let (topic, payload) = rest
        .split_at_checked(u16::from_be_bytes(*len).into())
        .ok_or(Error::Protocol)?;
    // more than was subscribed with
    if kind & 0b0110 != 0 {
        return Err(Error::Protocol);
    }
    Ok(Event::Message {
        topic: String::from_utf8(topic.to_vec()).map_err(|_| Error::Protocol)?,
        payload: payload.to_vec(),
        retained: kind & 1 == 1,
    })
}

fn text(to: &mut Vec<u8>, text: &str) -> Result<(), Error> {
    let len = u16::try_from(text.len()).map_err(|_| Error::Protocol)?;
    to.extend(len.to_be_bytes());
    to.extend(text.as_bytes());
    Ok(())
}

/// A packet: its kind, the length in groups of seven bits, the body.
fn packet(kind: u8, body: &[u8]) -> Result<Vec<u8>, Error> {
    if body.len() >= 1 << 28 {
        return Err(Error::Protocol);
    }
    let mut out = vec![kind];
    let mut rest = body.len();
    loop {
        let group = (rest & 0x7F) as u8;
        rest >>= 7;
        out.push(group | if rest > 0 { 0x80 } else { 0 });
        if rest == 0 {
            break;
        }
    }
    out.extend(body);
    Ok(out)
}

fn read_packet(from: &mut impl Read) -> Result<(u8, Vec<u8>), Error> {
    let mut byte = [0];
    from.read_exact(&mut byte)?;
    let kind = byte[0];
    let mut len = 0_usize;
    for group in 0.. {
        if group == 4 {
            return Err(Error::Protocol);
        }
        from.read_exact(&mut byte)?;
        len |= usize::from(byte[0] & 0x7F) << (7 * group);
        if byte[0] & 0x80 == 0 {
            break;
        }
    }
    if len > MAX_PACKET {
        return Err(Error::Protocol);
    }
    let mut body = vec![0; len];
    from.read_exact(&mut body)?;
    Ok((kind, body))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use super::*;

    #[test]
    fn a_password_never_leaves_the_local_network() {
        for (ip, local) in [
            ("127.0.0.1", true),
            ("192.168.1.2", true),
            ("10.0.0.1", true),
            ("::1", true),
            ("fd00::1", true),
            ("fe80::1", true),
            ("::ffff:192.168.1.2", true),
            ("8.8.8.8", false),
            ("::ffff:8.8.8.8", false),
            ("2001:db8::1", false),
        ] {
            assert_eq!(is_local(ip.parse().expect("an address")), local, "{ip}");
        }
        let gone = Message {
            topic: "t",
            payload: "",
        };
        let there = Options {
            address: "192.0.2.1",
            client_id: "c",
            user: "u",
            password: "p",
            keep_alive: TIMEOUT,
            will: gone,
        };
        assert!(matches!(connect(&there), Err(Error::NotLocal)));
    }

    fn options(address: &str) -> Options<'_> {
        Options {
            address,
            client_id: "me",
            user: "u",
            password: "pw",
            keep_alive: Duration::from_secs(45),
            will: Message {
                topic: "t/status",
                payload: "offline",
            },
        }
    }

    /// A broker for one client: answers its sign-in with `code` and goes on with `then`.
    fn broker(code: u8, then: impl FnOnce(TcpStream) + Send + 'static) -> (String, JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address").to_string();
        let run = move || {
            let (mut stream, _) = listener.accept().expect("a client");
            let (kind, body) = read_packet(&mut stream).expect("a sign-in");
            assert_eq!(kind, 0x10);
            stream.write_all(&[0x20, 2, 0, code]).expect("an answer");
            then(stream);
            body
        };
        (address, thread::spawn(run))
    }

    #[test]
    fn signs_in_talks_and_hears() {
        let (address, broker) = broker(0, |mut s| {
            assert_eq!(
                read_packet(&mut s).expect("subscribe"),
                (0x82, b"\0\x01\0\x03t/+\0".to_vec())
            );
            assert_eq!(
                read_packet(&mut s).expect("publish"),
                (0x31, b"\0\x03t/ahi".to_vec())
            );
            assert_eq!(read_packet(&mut s).expect("ping"), (0xC0, vec![]));
            s.write_all(b"\x90\x03\0\x01\0\x30\x06\0\x03t/b!\x31\x06\0\x03t/c?\xD0\0")
                .expect("answers");
            assert_eq!(read_packet(&mut s).expect("goodbye"), (0xE0, vec![]));
        });
        let (mut client, mut incoming) = connect(&options(&address)).expect("connected");
        client.subscribe("t/+").expect("subscribe");
        let hi = Message {
            topic: "t/a",
            payload: "hi",
        };
        client.publish(hi, true).expect("publish");
        client.ping().expect("ping");
        let heard = |topic: &str, payload: &[u8], retained| Event::Message {
            topic: topic.into(),
            payload: payload.into(),
            retained,
        };
        assert_eq!(incoming.next_event().expect("one"), heard("t/b", b"!", false));
        assert_eq!(incoming.next_event().expect("two"), heard("t/c", b"?", true));
        assert_eq!(incoming.next_event().expect("three"), Event::Pong);
        client.disconnect().expect("goodbye");
        assert!(incoming.next_event().is_err(), "the other half ends as well");
        let sign_in = broker.join().expect("the broker");
        assert_eq!(
            sign_in,
            b"\0\x04MQTT\x04\xE6\0\x2D\0\x02me\0\x08t/status\0\x07offline\0\x01u\0\x02pw"
        );
    }

    #[test]
    fn says_why_it_was_refused() {
        for (code, sign_in) in [(5, true), (4, true), (3, false)] {
            let (address, broker) = broker(code, drop);
            let err = connect(&options(&address)).expect_err("refused");
            assert_eq!(matches!(err, Error::SignIn), sign_in, "{err}");
            broker.join().expect("the broker");
        }
    }

    #[test]
    fn addresses() {
        assert_eq!(host_and_port(" pi ").expect("a name"), ("pi", 1883));
        assert_eq!(host_and_port("10.0.0.2:99").expect("a port"), ("10.0.0.2", 99));
        assert_eq!(host_and_port("fe80::1").expect("v6"), ("fe80::1", 1883));
        assert_eq!(host_and_port("[fe80::1]:99").expect("v6"), ("fe80::1", 99));
        assert!(host_and_port("").is_err() && host_and_port("pi:x").is_err());
    }

    #[test]
    fn lengths_and_nonsense() {
        for len in [0, 127, 128, 16_384] {
            let out = packet(0x30, &vec![7; len]).expect("a packet");
            assert_eq!(
                read_packet(&mut out.as_slice()).expect("the same"),
                (0x30, vec![7; len])
            );
        }
        let endless = [0x30, 0xFF, 0xFF, 0xFF, 0xFF, 1];
        assert!(matches!(
            read_packet(&mut endless.as_slice()),
            Err(Error::Protocol)
        ));
        let huge = [0x30, 0xFF, 0xFF, 0x7F];
        assert!(matches!(read_packet(&mut huge.as_slice()), Err(Error::Protocol)));
        assert!(message(0x30, &[0, 9, b'x']).is_err());
    }
}
