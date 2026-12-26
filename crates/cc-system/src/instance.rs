//! One running CaseControl per signed-in user.
//!
//! The first process claims a named mutex and [listens](Instance::listen) on a hidden window; a later one finds the
//! mutex taken, [hands over](hand_over) its command line and ends. Names and message format are those of
//! `tauri-plugin-single-instance`, which releases up to 0.1.4 used, so an old and a new version understand each other
//! during an update.

use crate::Error;

/// A command line as UTF-8, working folder first, separated by NUL without one at the end.
const ARGS: usize = 1543;
/// The same separated by `|` and ended by NUL, as older releases send it.
const ARGS_OLD: usize = 1542;

/// This process is the running instance until the value is dropped.
#[derive(Debug)]
pub struct Instance {
    id: String,
    #[cfg(windows)]
    _mutex: crate::sys::instance::Mutex,
}

/// Hears later instances until it is dropped.
#[derive(Debug)]
pub struct Listener {
    #[cfg(windows)]
    _window: crate::sys::instance::Listener,
}

/// Makes this process the running instance of the app `id`, or returns `None` when there is one already.
pub fn claim(id: &str) -> Result<Option<Instance>, Error> {
    #[cfg(windows)]
    {
        Ok(
            crate::sys::instance::Mutex::claim(&format!("{id}-sim"))?.map(|mutex| Instance {
                id: id.to_owned(),
                _mutex: mutex,
            }),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(Error::Unsupported)
    }
}

impl Instance {
    /// Calls `heard` with the command line (program name first) of every later instance, on the calling thread, which
    /// has to handle window messages. The other instance waits until `heard` returns.
    pub fn listen(&self, heard: impl Fn(Vec<String>) + 'static) -> Result<Listener, Error> {
        #[cfg(windows)]
        {
            let (class, name) = window_names(&self.id);
            let heard = move |kind: usize, bytes: &[u8]| {
                if let Some(args) = decode(kind, bytes) {
                    heard(args);
                }
            };
            Ok(Listener {
                _window: crate::sys::instance::Listener::open(&class, &name, Box::new(heard))?,
            })
        }
        #[cfg(not(windows))]
        {
            let _ = (heard, &self.id);
            Err(Error::Unsupported)
        }
    }
}

/// Gives `args` (program name first) to the running instance of the app `id`, together with the right to come to the
/// front, and waits up to ten seconds until it has dealt with them. Returns whether it has.
pub fn hand_over(id: &str, args: &[String]) -> bool {
    #[cfg(windows)]
    {
        let (class, name) = window_names(id);
        let folder = std::env::current_dir().unwrap_or_default();
        crate::sys::instance::send(&class, &name, ARGS, &encode(&folder.to_string_lossy(), args))
    }
    #[cfg(not(windows))]
    {
        let _ = (id, args);
        false
    }
}

fn window_names(id: &str) -> (String, String) {
    (format!("{id}-sic"), format!("{id}-siw"))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn encode(folder: &str, args: &[String]) -> Vec<u8> {
    let mut out = folder.as_bytes().to_vec();
    for arg in args {
        out.push(0);
        out.extend_from_slice(arg.as_bytes());
    }
    out
}

/// The arguments in a message of `kind`; `None` for other messages.
#[cfg_attr(not(windows), allow(dead_code))]
fn decode(kind: usize, bytes: &[u8]) -> Option<Vec<String>> {
    let (bytes, separator) = match kind {
        ARGS => (bytes, '\0'),
        ARGS_OLD => (bytes.split(|b| *b == 0).next().unwrap_or_default(), '|'),
        _ => return None,
    };
    let text = String::from_utf8_lossy(bytes);
    Some(text.split(separator).skip(1).map(str::to_owned).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|&a| a.to_owned()).collect()
    }

    #[test]
    fn command_lines_round_trip() {
        for list in [
            args(&[]),
            args(&[r"C:\Apps\casecontrol.exe"]),
            args(&["casecontrol.exe", "--hidden", "two words", "a|b", "ü", ""]),
        ] {
            assert_eq!(decode(ARGS, &encode(r"C:\Users\x", &list)), Some(list));
        }
    }

    #[test]
    fn messages_of_older_releases_are_understood() {
        assert_eq!(
            decode(ARGS_OLD, b"C:\\Users\\x|casecontrol.exe|--quit\0"),
            Some(args(&["casecontrol.exe", "--quit"]))
        );
        assert_eq!(decode(7, b"x"), None);
    }

    /// The whole way between two "instances" of an app only this test knows.
    #[cfg(windows)]
    #[test]
    fn a_second_instance_hands_over_its_command_line() {
        let id = format!("casecontrol-test-{}", std::process::id());
        let first = claim(&id).expect("claims").expect("is the first");
        assert!(claim(&id).expect("asks").is_none(), "only one instance");
        let (tx, rx) = std::sync::mpsc::channel();
        let listener = first
            .listen(move |args| tx.send(args).expect("the test listens"))
            .expect("listens");
        let sender = std::thread::spawn({
            let id = id.clone();
            move || hand_over(&id, &args(&["casecontrol.exe", "--quit"]))
        });
        while !sender.is_finished() {
            crate::sys::instance::handle_messages();
            std::thread::yield_now();
        }
        assert!(sender.join().expect("sends"));
        assert_eq!(rx.try_recv(), Ok(args(&["casecontrol.exe", "--quit"])));
        drop(listener);
        drop(first);
        assert!(claim(&id).expect("claims again").is_some());
    }
}
