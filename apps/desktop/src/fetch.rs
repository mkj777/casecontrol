//! One HTTPS request in a process of its own.
//!
//! Windows' HTTPS stack brings libraries, threads and a few megabytes of memory along and keeps them until the process
//! ends. CaseControl asks for updates every six hours and otherwise wants to take up nothing, so it starts itself once
//! more for each request: `<exe> --fetch <address> <accept> <seconds> <largest answer>`. That process opens no device,
//! no file and no setting; it writes the answer to its output (a line with the status, then the body, or `!` and why
//! it failed) and ends, at the latest when the process that asked does.

use std::ffi::{OsStr, OsString};
use std::io::{Read as _, Write as _};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The flag that starts the request.
pub const FETCH_FLAG: &str = "--fetch";

/// Exit code for a command line that is not a complete request.
const EXIT_BAD_ARGS: i32 = 2;
/// Time a request gets beyond its own timeout before its process ends anyway.
const GRACE: Duration = Duration::from_secs(60);
/// The console window a debug build would open for the child.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Gets `url` (`https://` only) and returns the status and the body. Blocks; see [`cc_system::http::get`].
pub fn get(url: &str, accept: &str, timeout: Duration, limit: usize) -> Result<(u32, Vec<u8>), String> {
    use std::os::windows::process::CommandExt as _;
    let exe =
        std::env::current_exe().map_err(|err| format!("cannot find the CaseControl executable: {err}"))?;
    let mut child = Command::new(exe)
        .args([FETCH_FLAG, url, accept])
        .args([timeout.as_secs().to_string(), limit.to_string()])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|err| format!("cannot start the request: {err}"))?;
    let mut answer = Vec::new();
    let read = match child.stdout.take() {
        Some(out) => out.take(limit as u64 + 1024).read_to_end(&mut answer),
        None => Ok(0),
    };
    let _ = child.wait();
    read.map_err(|err| format!("the request was cut off: {err}"))?;
    parse_answer(answer)
}

fn parse_answer(mut answer: Vec<u8>) -> Result<(u32, Vec<u8>), String> {
    let end = answer
        .iter()
        .position(|b| *b == b'\n')
        .ok_or("the request ended without an answer")?;
    let body = answer.split_off(end + 1);
    let line = String::from_utf8_lossy(&answer);
    let line = line.trim_end();
    match line.strip_prefix('!') {
        Some(why) => Err(why.to_owned()),
        None => {
            let status = line
                .parse()
                .map_err(|_| "the request's answer is damaged".to_owned())?;
            Ok((status, body))
        }
    }
}

/// A request on the command line.
#[derive(Debug, PartialEq, Eq)]
struct Request {
    url: String,
    accept: String,
    timeout: Duration,
    limit: usize,
}

fn parse_request(args: &[OsString]) -> Option<Request> {
    let [url, accept, seconds, limit] = args else {
        return None;
    };
    Some(Request {
        url: url.to_str()?.to_owned(),
        accept: accept.to_str()?.to_owned(),
        timeout: Duration::from_secs(seconds.to_str()?.parse().ok()?),
        limit: limit.to_str()?.parse().ok()?,
    })
}

/// Entry point for `main`: `None` unless the first argument asks for a request; otherwise its exit code.
pub fn fetch_main(args: impl IntoIterator<Item = OsString>) -> Option<i32> {
    let args: Vec<OsString> = args.into_iter().skip(1).collect();
    let (flag, rest) = args.split_first()?;
    if flag != OsStr::new(FETCH_FLAG) {
        return None;
    }
    let Some(request) = parse_request(rest) else {
        return Some(EXIT_BAD_ARGS);
    };
    // nobody waits for the answer any more: the other end is closed when that process ends
    std::thread::spawn(|| {
        let _ = std::io::stdin().read(&mut [0]);
        std::process::exit(1);
    });
    std::thread::spawn(move || {
        std::thread::sleep(request.timeout + GRACE);
        std::process::exit(1);
    });
    let mut out = std::io::stdout().lock();
    let written = match cc_system::http::get(&request.url, &request.accept, request.timeout, request.limit) {
        Ok((status, body)) => writeln!(out, "{status}").and_then(|()| out.write_all(&body)),
        Err(err) => writeln!(out, "!{err}"),
    };
    Some(i32::from(written.and_then(|()| out.flush()).is_err()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn answers_are_read_as_written() {
        assert_eq!(
            parse_answer(b"200\n{\"a\":1}\n".to_vec()),
            Ok((200, b"{\"a\":1}\n".to_vec()))
        );
        assert_eq!(parse_answer(b"404\n".to_vec()), Ok((404, Vec::new())));
        assert_eq!(
            parse_answer(b"!no connection\r\n".to_vec()),
            Err("no connection".into())
        );
        assert!(parse_answer(Vec::new()).is_err(), "the process ended early");
        assert!(parse_answer(b"20".to_vec()).is_err());
        assert!(parse_answer(b"x\nbody".to_vec()).is_err());
    }

    #[test]
    fn only_a_complete_request_is_one() {
        assert_eq!(
            parse_request(&os(&["https://example.com/a b", "*/*", "60", "100"])),
            Some(Request {
                url: "https://example.com/a b".into(),
                accept: "*/*".into(),
                timeout: Duration::from_secs(60),
                limit: 100
            })
        );
        for bad in [
            &["https://example.com"][..],
            &["https://example.com", "*/*", "x", "100"],
            &["https://example.com", "*/*", "60", "100", "more"],
            &[],
        ] {
            assert_eq!(parse_request(&os(bad)), None, "{bad:?}");
        }
        assert_eq!(fetch_main(os(&["casecontrol.exe"])), None);
        assert_eq!(fetch_main(os(&["casecontrol.exe", "--hidden", "--fetch"])), None);
        assert_eq!(
            fetch_main(os(&["casecontrol.exe", "--fetch"])),
            Some(EXIT_BAD_ARGS)
        );
    }
}
