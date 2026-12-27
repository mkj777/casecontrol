//! The log: one text file per day under `%LOCALAPPDATA%\CaseControl\logs`, plus stderr in debug builds.
//!
//! `CASECONTROL_LOG` chooses what is written, like `RUST_LOG`: a level (`debug`) or levels per crate
//! (`info,cc_engine=trace`). Without it everything from `info` up is written. Lines are written at once, so nothing is
//! lost when the process ends.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use tracing::field::{Field, Visit};
use tracing::level_filters::LevelFilter;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Environment variable that says what is logged.
pub const LOG_ENV_VAR: &str = "CASECONTROL_LOG";

/// Start of the names of the app's log files (`casecontrol.YYYY-MM-DD.log`).
const LOG_PREFIX: &str = "casecontrol.";

/// Start of the names of the start-up task's log files (`boot-apply-YYYY-MM-DD.log`, ADR 0001 #42).
pub const BOOT_LOG_PREFIX: &str = "boot-apply-";

/// How many daily files of each kind are kept.
const MAX_LOG_FILES: usize = 14;

/// Starts the app's log. Call it once, before anything is logged. Without a file the app runs on and says why on
/// stderr (debug builds).
pub fn init() {
    let dir = crate::world::paths().map(|p| p.logs_dir);
    let file = dir.as_deref().map(|dir| DailyFile::open(dir, LOG_PREFIX));
    let problem = match &file {
        Some(Ok(_)) => None,
        Some(Err(err)) => Some(err.clone()),
        None => Some("cannot determine the local data directory".to_owned()),
    };
    if start(file.and_then(Result::ok))
        && let Some(problem) = problem
    {
        tracing::warn!("no log file: {problem}");
    }
}

/// Starts the log of the start-up task's instance (`--apply-at-boot`, ADR 0001 #42) in `dir`. Returns the file's
/// path, or why there is no file (then nothing is logged to one). `pending` are lines from before the folder was
/// known.
pub fn init_boot(dir: &Path, pending: &[String]) -> Result<PathBuf, String> {
    let file = DailyFile::open(dir, BOOT_LOG_PREFIX)?;
    let path = dir.join(log_name(BOOT_LOG_PREFIX, file.day));
    start(Some(file));
    for line in pending {
        tracing::info!("{line}");
    }
    Ok(path)
}

/// Makes `file` the place everything is logged to; `false` when there is a log already (in tests).
fn start(file: Option<DailyFile>) -> bool {
    let filter = Filter::parse(&std::env::var(LOG_ENV_VAR).unwrap_or_default());
    tracing::subscriber::set_global_default(Log {
        filter,
        file: Mutex::new(file),
    })
    .is_ok()
}

/// Days since 1970-01-01 (UTC) and the seconds and microseconds of that day.
fn now() -> (i64, u32, u32) {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = t.as_secs();
    ((secs / 86_400) as i64, (secs % 86_400) as u32, t.subsec_micros())
}

fn date(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The name of the log file for a day.
fn log_name(prefix: &str, days: i64) -> String {
    format!("{prefix}{}.log", date(days))
}

/// The proleptic Gregorian date of the day `days` after 1970-01-01 (H. Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// A log file that changes at midnight (UTC).
#[derive(Debug)]
struct DailyFile {
    dir: PathBuf,
    prefix: &'static str,
    day: i64,
    file: File,
}

impl DailyFile {
    fn open(dir: &Path, prefix: &'static str) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let day = now().0;
        let path = dir.join(log_name(prefix, day));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        prune(dir, prefix, MAX_LOG_FILES);
        Ok(Self {
            dir: dir.to_owned(),
            prefix,
            day,
            file,
        })
    }

    fn write(&mut self, day: i64, line: &str) {
        if day != self.day
            && let Ok(next) = Self::open(&self.dir, self.prefix)
        {
            *self = next;
        }
        // There is nowhere left to report a failure to.
        let _ = self.file.write_all(line.as_bytes());
    }
}

/// Deletes the oldest `{prefix}*.log` files in `dir` beyond the newest `keep` (by name, which sorts by date).
fn prune(dir: &Path, prefix: &str, keep: usize) {
    let Ok(items) = std::fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<String> = items
        .flatten()
        .map(|i| i.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && n.ends_with(".log"))
        .collect();
    names.sort();
    let excess = names.len().saturating_sub(keep);
    for name in &names[..excess] {
        let _ = std::fs::remove_file(dir.join(name));
    }
}

/// What is logged: a level per crate or module path, and one for everything else.
#[derive(Debug, PartialEq, Eq)]
struct Filter {
    /// The longest matching path counts.
    paths: Vec<(String, LevelFilter)>,
    rest: LevelFilter,
}

impl Filter {
    /// Reads `CASECONTROL_LOG`; what cannot be understood is left out.
    fn parse(text: &str) -> Self {
        let mut filter = Self {
            paths: Vec::new(),
            rest: LevelFilter::INFO,
        };
        for part in text.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            match part.split_once('=') {
                Some((path, level)) => {
                    if let Ok(level) = level.parse() {
                        filter.paths.push((path.to_owned(), level));
                    }
                }
                None => match part.parse() {
                    Ok(level) => filter.rest = level,
                    Err(_) => filter.paths.push((part.to_owned(), LevelFilter::TRACE)),
                },
            }
        }
        filter
    }

    fn level(&self, target: &str) -> LevelFilter {
        self.paths
            .iter()
            .filter(|(path, _)| {
                target
                    .strip_prefix(path.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with("::"))
            })
            .max_by_key(|(path, _)| path.len())
            .map_or(self.rest, |(_, level)| *level)
    }
}

#[derive(Debug)]
struct Log {
    filter: Filter,
    file: Mutex<Option<DailyFile>>,
}

impl Subscriber for Log {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= self.filter.level(metadata.target())
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        self.filter
            .paths
            .iter()
            .map(|(_, level)| *level)
            .chain([self.filter.rest])
            .max()
    }

    fn event(&self, event: &Event<'_>) {
        let (day, secs, micros) = now();
        let line = line(event, day, secs, micros);
        if cfg!(debug_assertions) {
            let _ = std::io::stderr().write_all(line.as_bytes());
        }
        if let Some(file) = &mut *self.file.lock() {
            file.write(day, &line);
        }
    }

    // CaseControl has no spans.
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// `2026-12-24T09:15:30.123456Z  INFO cc_engine::engine: engine started devices=5`
fn line(event: &Event<'_>, day: i64, secs: u32, micros: u32) -> String {
    let meta = event.metadata();
    let mut fields = Fields::default();
    event.record(&mut fields);
    format!(
        "{}T{:02}:{:02}:{:02}.{micros:06}Z {:>5} {}: {}{}\n",
        date(day),
        secs / 3600,
        secs / 60 % 60,
        secs % 60,
        meta.level(),
        meta.target(),
        fields.message,
        fields.rest,
    )
}

#[derive(Default)]
struct Fields {
    message: String,
    rest: String,
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        // Writing to a string cannot fail.
        let _ = if field.name() == "message" {
            write!(self.message, "{value:?}")
        } else {
            let gap = if self.message.is_empty() && self.rest.is_empty() {
                ""
            } else {
                " "
            };
            write!(self.rest, "{gap}{}={value:?}", field.name())
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_carry_the_utc_date() {
        assert_eq!(log_name(BOOT_LOG_PREFIX, 0), "boot-apply-1970-01-01.log");
        assert_eq!(log_name(BOOT_LOG_PREFIX, 19_782), "boot-apply-2024-02-29.log");
        assert_eq!(log_name(LOG_PREFIX, 19_783), "casecontrol.2024-03-01.log");
        assert_eq!(log_name(LOG_PREFIX, 20_784), "casecontrol.2026-11-27.log");
    }

    #[test]
    fn only_the_newest_files_are_kept() {
        let dir = std::env::temp_dir().join(format!("casecontrol-log-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        for name in [
            "boot-apply-2026-11-25.log",
            "boot-apply-2026-11-26.log",
            "boot-apply-2026-11-27.log",
            "casecontrol.2026-11-20.log",
        ] {
            std::fs::write(dir.join(name), b"x").expect("writes");
        }
        prune(&dir, BOOT_LOG_PREFIX, 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .expect("lists")
            .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "boot-apply-2026-11-26.log",
                "boot-apply-2026-11-27.log",
                "casecontrol.2026-11-20.log"
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_filter_reads_what_rust_log_reads() {
        assert_eq!(Filter::parse("").rest, LevelFilter::INFO);
        assert_eq!(Filter::parse("debug").rest, LevelFilter::DEBUG);
        assert_eq!(Filter::parse("off").rest, LevelFilter::OFF);
        let f = Filter::parse("warn, cc_engine=debug,cc_engine::worker=trace,nonsense=loud");
        assert_eq!(f.level("cc_hid"), LevelFilter::WARN);
        assert_eq!(f.level("cc_engine"), LevelFilter::DEBUG);
        assert_eq!(f.level("cc_engine::engine"), LevelFilter::DEBUG);
        assert_eq!(f.level("cc_engine::worker"), LevelFilter::TRACE);
        assert_eq!(f.level("cc_engine_extra"), LevelFilter::WARN);
        assert_eq!(f.level("nonsense"), LevelFilter::WARN);
        assert_eq!(
            Filter::parse("cc_hid").level("cc_hid::hotplug"),
            LevelFilter::TRACE
        );
    }

    #[test]
    fn a_line_holds_time_level_target_message_and_fields() {
        let dir = std::env::temp_dir().join(format!("casecontrol-line-test-{}", std::process::id()));
        let log = Log {
            filter: Filter::parse("info"),
            file: Mutex::new(Some(DailyFile::open(&dir, LOG_PREFIX).expect("opens"))),
        };
        tracing::subscriber::with_default(log, || {
            tracing::info!(target: "a::b", devices = 5, name = "x", err = %"broken", "engine started");
            tracing::debug!(target: "a::b", "left out");
        });
        let text = std::fs::read_to_string(dir.join(log_name(LOG_PREFIX, now().0))).expect("reads");
        let _ = std::fs::remove_dir_all(&dir);
        let (time, rest) = text.split_at(27);
        assert!(time.ends_with('Z') && time.as_bytes()[10] == b'T', "{text}");
        assert_eq!(
            rest,
            "  INFO a::b: engine started devices=5 name=\"x\" err=broken\n"
        );
    }
}
