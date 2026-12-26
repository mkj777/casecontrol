//! Silent auto-update from GitHub releases (ADR 0001 #39), the app's only network access.
//!
//! Behaviour:
//! - Release builds ask [`ENDPOINT`] once after the start and then every [`CHECK_INTERVAL`].
//! - A newer release is downloaded in the background, its signature verified, and stored as the *pending update* under
//!   `%LOCALAPPDATA%\CaseControl\updates` ([`PendingStore`]).
//! - The pending update is installed on the next quit (tray Quit, `--quit`) after the devices were released, and on the
//!   next start before the engine opens any device; never at a session end, where Windows may kill a running installer.
//!   On quit the app stays closed; on start the installer starts the new version with the same arguments.
//! - Settings shows the status (ADR 0001 #41, [`Updater::view`]). "Check for updates" runs [`Updater::check_once`] now
//!   (the same check, download and store as the background check; a check that is already running is not started
//!   twice). "Update now" first makes sure of the pending update ([`Updater::prepare_install`]); then the app closes,
//!   releases the devices and installs it. No dialog: every step is logged; a failure (offline, GitHub down, bad
//!   signature) is shown as the status and retried at the next interval. The NSIS installer runs quietly, per user.
//! - Debug builds never check, download or install ([`enabled_for_build`]).
//!
//! A release is announced by `latest.json`, in the format Tauri's updater reads, because versions up to 0.1.4 use that:
//! `version`, and per platform the installer's address and its minisign signature (base64 of the signature file). The
//! signed comment must name the same version, so an old installer cannot be passed off as a new one.
//!
//! The decisions live in [`Updater`], which reaches the outside only through [`UpdateBackend`], so the state machine is
//! unit-tested without network or installer; [`Releases`] is the real implementation. The requests themselves run in
//! a process of their own ([`crate::fetch`]).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the latest release is announced.
pub const ENDPOINT: &str = "https://github.com/mkj777/CaseControl/releases/latest/download/latest.json";

/// The minisign key releases are signed with (key id 415776BB651163F2).
const PUBLIC_KEY: &str = "RWTyYxFlu3ZXQbs/wg6OVR7JoXrkMnvUhG1GXYaMu7k74EU+nCV2zdtZ";

/// The names of this platform in `latest.json`, best first.
const TARGETS: [&str; 2] = ["windows-x86_64-nsis", "windows-x86_64"];

/// Time between two update checks while the app runs (the first one runs right after the start).
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Timeout for the request to the update endpoint.
const CHECK_TIMEOUT: Duration = Duration::from_secs(60);

/// Timeout for downloading the installer.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Largest `latest.json` that is read.
const MAX_MANIFEST: usize = 1024 * 1024;

/// Largest installer that is downloaded.
const MAX_INSTALLER: usize = 256 * 1024 * 1024;

/// Whether this build checks for and installs updates: release builds only, and never the sample world.
pub fn enabled_for_build() -> bool {
    !cfg!(debug_assertions) && !crate::world::is_demo()
}

/// Directory of the pending update: `%LOCALAPPDATA%\CaseControl\updates`. `None` without a home directory.
pub fn updates_dir() -> Option<PathBuf> {
    crate::world::paths().map(|p| p.state_dir().join("updates"))
}

/// A release the update endpoint announced as newer than the running version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Announced {
    /// The announced version.
    pub version: String,
    /// The endpoint's raw `latest.json`; enough to verify the update later without the network.
    pub manifest: Value,
}

/// What the updater needs from outside. Implementations block.
pub trait UpdateBackend: Send + Sync {
    /// Asks the endpoint for the latest release. `Ok(None)` when it is not newer than the running version.
    fn check(&self) -> Result<Option<Announced>, String>;
    /// Downloads the installer of `announced` and verifies its signature.
    fn download(&self, announced: &Announced) -> Result<Vec<u8>, String>;
    /// Verifies a stored installer against its stored manifest. `Ok(Some(version))` when it is valid and still newer
    /// than the running version, `Ok(None)` when it is no longer an update (e.g. already installed).
    fn verify(&self, manifest: &Value, bytes: &[u8]) -> Result<Option<String>, String>;
    /// Starts `installer` (quiet, per user). The caller has to end the process right after.
    fn install(&self, installer: &Path, restart: &Restart) -> Result<(), String>;
}

/// Whether and how the installer starts CaseControl after installing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restart {
    /// It does not (install on quit).
    No,
    /// With these arguments: those of this process (install on start), or those without `--hidden` (Update now).
    With(Vec<String>),
}

/// Shown for a build without updates, as the `disabled` status's reason and the refusal of the update commands.
pub const DISABLED_REASON: &str = "Updates are only available in installed builds";

/// A downloaded, verified update waiting for the next quit or start.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// The release it belongs to.
    pub announced: Announced,
    /// The installer bytes.
    pub bytes: Vec<u8>,
}

/// Stores the pending update as two files: `pending.bin` (installer) and `pending.json` ([`Announced`]). The JSON file
/// is written last and removed first, so it marks a complete pending update; both are written to a temporary file
/// and renamed, so a quit during a download never sees a half-written installer. A third file, `pending.attempted`,
/// marks that its installer was started once: the update stays in place until the installer really launched (the
/// process ends then), and a pending update whose installer already ran without installing it is discarded instead
/// of started again, so a failing installer cannot cause a start/install loop. The installer runs from a fourth file,
/// written from the bytes that were verified.
#[derive(Debug, Clone)]
pub struct PendingStore {
    dir: PathBuf,
}

const PENDING_JSON: &str = "pending.json";
const PENDING_BIN: &str = "pending.bin";
const PENDING_ATTEMPTED: &str = "pending.attempted";
const INSTALLER: &str = "CaseControl-setup.exe";

impl PendingStore {
    /// A store in `dir` (created on the first save).
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The store directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The announced release of the pending update, without reading the installer. `None` when nothing is pending or
    /// the marker is unreadable.
    pub fn pending_version(&self) -> Option<String> {
        let text = fs::read_to_string(self.dir.join(PENDING_JSON)).ok()?;
        serde_json::from_str::<Announced>(&text).ok().map(|a| a.version)
    }

    /// Loads the pending update. `Ok(None)` when nothing is pending; an error when the files are damaged.
    pub fn load(&self) -> Result<Option<Pending>, String> {
        let text = match fs::read_to_string(self.dir.join(PENDING_JSON)) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("cannot read {PENDING_JSON}: {err}")),
        };
        let announced: Announced =
            serde_json::from_str(&text).map_err(|err| format!("invalid {PENDING_JSON}: {err}"))?;
        let bytes = fs::read(self.dir.join(PENDING_BIN))
            .map_err(|err| format!("cannot read {PENDING_BIN}: {err}"))?;
        Ok(Some(Pending { announced, bytes }))
    }

    /// Replaces the pending update.
    pub fn save(&self, announced: &Announced, bytes: &[u8]) -> Result<(), String> {
        fs::create_dir_all(&self.dir)
            .map_err(|err| format!("cannot create {}: {err}", self.dir.display()))?;
        // Remove the marker first so a crash between the two writes leaves no marker pointing at the wrong installer.
        remove_if_exists(&self.dir.join(PENDING_JSON))?;
        remove_if_exists(&self.dir.join(PENDING_ATTEMPTED))?;
        write_atomic(&self.dir.join(PENDING_BIN), bytes)?;
        let json = serde_json::to_vec_pretty(announced)
            .map_err(|err| format!("cannot serialize the pending update: {err}"))?;
        write_atomic(&self.dir.join(PENDING_JSON), &json)
    }

    /// Removes the pending update (marker first). Missing files are fine.
    pub fn clear(&self) -> Result<(), String> {
        remove_if_exists(&self.dir.join(PENDING_JSON))?;
        remove_if_exists(&self.dir.join(PENDING_BIN))?;
        remove_if_exists(&self.dir.join(PENDING_ATTEMPTED))?;
        remove_if_exists(&self.dir.join(INSTALLER))
    }

    /// Writes verified installer bytes to a file that can be started.
    fn write_installer(&self, bytes: &[u8]) -> Result<PathBuf, String> {
        let path = self.dir.join(INSTALLER);
        write_atomic(&path, bytes)?;
        Ok(path)
    }

    /// Whether the installer of the pending update was started before.
    pub fn attempted(&self) -> bool {
        self.dir.join(PENDING_ATTEMPTED).exists()
    }

    /// Records that the installer of the pending update is being started.
    pub fn mark_attempted(&self) -> Result<(), String> {
        let path = self.dir.join(PENDING_ATTEMPTED);
        fs::write(&path, b"").map_err(|err| format!("cannot write {}: {err}", path.display()))
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|err| format!("cannot write {}: {err}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|err| format!("cannot move {} into place: {err}", tmp.display()))
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("cannot remove {}: {err}", path.display())),
    }
}

/// Result of one update check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    /// Updates are off in this build.
    Disabled,
    /// The endpoint announces nothing newer.
    UpToDate,
    /// The announced version is already downloaded and pending.
    AlreadyPending(String),
    /// A newer version was downloaded, verified and is now pending.
    Downloaded(String),
    /// The check, the download or storing failed; retried at the next interval.
    Failed(String),
    /// Another check (background or button) or an install is running; this one was not started.
    AlreadyRunning,
}

/// Result of trying to install the pending update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallOutcome {
    /// Updates are off in this build.
    Disabled,
    /// Nothing is pending.
    NothingPending,
    /// The pending update is not newer than the running version any more; it was removed.
    Stale,
    /// The pending update could not be read or failed verification; it was removed and is downloaded again later.
    Discarded(String),
    /// The installer was started for this version; the process has to end now.
    Installing(String),
    /// The installer could not be started (or was started before without installing it); the pending update was
    /// removed and is downloaded again later.
    Failed(String),
    /// A check is running ([`Updater::prepare_install`] only); nothing was installed.
    Busy,
}

/// What the updater is doing or did last, for the Settings page (ADR 0001 #41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    /// Updates are off in this build (debug builds).
    Disabled {
        /// Why, for the page to show ([`DISABLED_REASON`]).
        reason: String,
    },
    /// Nothing checked yet in this session.
    Idle,
    /// Asking the update endpoint.
    Checking,
    /// The endpoint announces nothing newer.
    UpToDate,
    /// Downloading and verifying a newer release.
    Downloading {
        /// The version being downloaded.
        version: String,
    },
    /// A downloaded, verified update is pending and nothing runs. Never stored: [`Updater::view`] derives it from the
    /// pending store, so it cannot outlive the update.
    Ready {
        /// The pending version.
        version: String,
    },
    /// The installer of this version is being started; the app ends right after.
    Installing {
        /// The version being installed.
        version: String,
    },
    /// The last check, download or install failed.
    Failed {
        /// Why.
        error: String,
    },
}

/// The update state the Settings page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateView {
    /// What the updater is doing or did last.
    pub status: UpdateStatus,
    /// The version of the downloaded update waiting to be installed ("Update now" is possible), if any.
    pub pending: Option<String>,
}

/// Called with the new view after every status change.
pub type StatusListener = Box<dyn Fn(&UpdateView) + Send + Sync>;

/// The update state machine: when to check, what to keep, when to install, and what to show.
pub struct Updater<B> {
    backend: B,
    store: PendingStore,
    enabled: bool,
    /// What runs or ran last (never [`UpdateStatus::Ready`], see [`Updater::view`]).
    status: Mutex<UpdateStatus>,
    /// Set while a check runs and once [`Updater::prepare_install`] succeeded, so nothing starts twice.
    running: AtomicBool,
    listener: Option<StatusListener>,
}

impl<B: std::fmt::Debug> std::fmt::Debug for Updater<B> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Updater")
            .field("backend", &self.backend)
            .field("store", &self.store)
            .field("enabled", &self.enabled)
            .field("status", &*self.status.lock())
            .field("running", &self.running.load(Ordering::Acquire))
            .finish_non_exhaustive()
    }
}

/// Clears [`Updater::running`] when a check or an install ends, also on a panic.
struct RunningGuard<'a>(&'a AtomicBool);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl<B: UpdateBackend> Updater<B> {
    /// An updater over `backend` keeping its pending update in `store`. With `enabled == false` (debug builds, see
    /// [`enabled_for_build`]) every operation is a logged no-op.
    pub fn new(backend: B, store: PendingStore, enabled: bool) -> Self {
        Self {
            backend,
            store,
            enabled,
            status: Mutex::new(UpdateStatus::Idle),
            running: AtomicBool::new(false),
            listener: None,
        }
    }

    /// Calls `listener` with the new view after every status change, on the thread that made it.
    #[must_use]
    pub fn with_listener(mut self, listener: impl Fn(&UpdateView) + Send + Sync + 'static) -> Self {
        self.listener = Some(Box::new(listener));
        self
    }

    /// Whether this updater checks and installs at all.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The current status and the pending version. While nothing runs (idle or up to date) and an update is pending,
    /// the status is [`UpdateStatus::Ready`]; it is derived from the store on every call, so it is never stale.
    pub fn view(&self) -> UpdateView {
        let stored = self.status.lock().clone();
        if !self.enabled {
            // A disabled updater may have no store directory; it never reads one.
            return UpdateView {
                status: UpdateStatus::Disabled {
                    reason: DISABLED_REASON.to_owned(),
                },
                pending: None,
            };
        }
        let pending = self.store.pending_version();
        let status = match (stored, &pending) {
            (UpdateStatus::Idle | UpdateStatus::UpToDate, Some(version)) => UpdateStatus::Ready {
                version: version.clone(),
            },
            (stored, _) => stored,
        };
        UpdateView { status, pending }
    }

    fn set_status(&self, status: UpdateStatus) {
        *self.status.lock() = status;
        if let Some(listener) = &self.listener {
            listener(&self.view());
        }
    }

    /// Claims the running flag; `None` while a check or an install already runs.
    fn claim(&self) -> Option<RunningGuard<'_>> {
        // `then`, not `then_some`: a guard built for nothing would clear the flag of the check that holds it.
        (!self.running.swap(true, Ordering::AcqRel)).then(|| RunningGuard(&self.running))
    }

    /// One check: ask the endpoint, download a newer release unless it is already pending, store it. Used by the
    /// background check and by "Check for updates"; while a check runs, or after [`Self::prepare_install`], another
    /// returns [`CheckOutcome::AlreadyRunning`] at once.
    pub fn check_once(&self) -> CheckOutcome {
        if !self.enabled {
            return CheckOutcome::Disabled;
        }
        let Some(_running) = self.claim() else {
            tracing::info!("update check: another check or an install is running; not starting a second one");
            return CheckOutcome::AlreadyRunning;
        };
        let outcome = self.check_claimed();
        match &outcome {
            // The view shows a pending update as ready.
            CheckOutcome::UpToDate | CheckOutcome::AlreadyPending(_) | CheckOutcome::Downloaded(_) => {
                self.set_status(UpdateStatus::UpToDate);
            }
            CheckOutcome::Failed(error) => self.set_status(UpdateStatus::Failed { error: error.clone() }),
            CheckOutcome::Disabled | CheckOutcome::AlreadyRunning => {}
        }
        outcome
    }

    fn check_claimed(&self) -> CheckOutcome {
        self.set_status(UpdateStatus::Checking);
        tracing::info!("update check: asking the update endpoint");
        let announced = match self.backend.check() {
            Ok(Some(announced)) => announced,
            Ok(None) => {
                tracing::info!("update check: up to date");
                return CheckOutcome::UpToDate;
            }
            Err(err) => {
                tracing::warn!(%err, "update check failed; retrying at the next interval");
                return CheckOutcome::Failed(err);
            }
        };
        if self.store.pending_version().as_deref() == Some(announced.version.as_str()) {
            tracing::info!(version = %announced.version, "update check: this version is already downloaded");
            return CheckOutcome::AlreadyPending(announced.version);
        }
        tracing::info!(version = %announced.version, "update available; downloading");
        self.set_status(UpdateStatus::Downloading {
            version: announced.version.clone(),
        });
        let bytes = match self.backend.download(&announced) {
            Ok(bytes) => bytes,
            Err(err) => {
                tracing::warn!(version = %announced.version, %err, "update download failed; retrying at the next interval");
                return CheckOutcome::Failed(err);
            }
        };
        if let Err(err) = self.store.save(&announced, &bytes) {
            tracing::warn!(version = %announced.version, %err, "cannot store the downloaded update; retrying at the next interval");
            return CheckOutcome::Failed(err);
        }
        tracing::info!(
            version = %announced.version,
            size = bytes.len(),
            dir = %self.store.dir().display(),
            "update downloaded and verified; installs on the next quit or start, or with Update now"
        );
        CheckOutcome::Downloaded(announced.version)
    }

    /// The pending update, verified, and its version, if it can be installed. One that is damaged, not signed by us, no
    /// longer newer or whose installer ran before without installing it is removed.
    fn installable(&self) -> Result<(String, Pending), InstallOutcome> {
        let pending = match self.store.load() {
            Ok(Some(pending)) => pending,
            Ok(None) => {
                tracing::debug!("no pending update");
                return Err(InstallOutcome::NothingPending);
            }
            Err(err) => {
                tracing::warn!(%err, "pending update is damaged; removing it");
                self.clear_logged();
                return Err(InstallOutcome::Discarded(err));
            }
        };
        let announced = &pending.announced;
        let version = match self.backend.verify(&announced.manifest, &pending.bytes) {
            Ok(Some(version)) => version,
            Ok(None) => {
                tracing::info!(version = %announced.version, "pending update is not newer than this version; removing it");
                self.clear_logged();
                return Err(InstallOutcome::Stale);
            }
            Err(err) => {
                tracing::warn!(version = %announced.version, %err, "pending update failed verification; removing it");
                self.clear_logged();
                return Err(InstallOutcome::Discarded(err));
            }
        };
        if self.store.attempted() {
            let err = format!("the installer of {version} ran before without installing it");
            tracing::warn!(%version, "pending update was started before and is still not installed; removing it");
            self.clear_logged();
            return Err(InstallOutcome::Failed(err));
        }
        Ok((version, pending))
    }

    /// Installs the pending update if there is a valid one. Call it only when no device is in use, and end the process
    /// when it returns [`InstallOutcome::Installing`]. The pending files stay until the installer really launched;
    /// they are marked as attempted first, so an update whose installer ran without installing it is discarded the
    /// next time instead of started again (no start/install loop), and they are removed when the installer cannot be
    /// started. `restart`: see [`UpdateBackend::install`].
    pub fn install_pending(&self, restart: &Restart) -> InstallOutcome {
        if !self.enabled {
            return InstallOutcome::Disabled;
        }
        let (version, pending) = match self.installable() {
            Ok(found) => found,
            Err(outcome) => return outcome,
        };
        if let Err(err) = self.store.mark_attempted() {
            // Without the marker a failing installer could loop; fall back to removing the update first.
            tracing::warn!(%err, "cannot mark the pending update as attempted; removing it before installing");
            self.clear_logged();
        }
        self.set_status(UpdateStatus::Installing {
            version: version.clone(),
        });
        tracing::info!(%version, ?restart, "starting the update installer");
        let started = self
            .store
            .write_installer(&pending.bytes)
            .and_then(|installer| self.backend.install(&installer, restart));
        match started {
            Ok(()) => InstallOutcome::Installing(version),
            Err(err) => {
                tracing::error!(%version, %err, "cannot start the update installer; downloading it again later");
                self.clear_logged();
                self.set_status(UpdateStatus::Failed { error: err.clone() });
                InstallOutcome::Failed(err)
            }
        }
    }

    /// The first half of "Update now" (ADR 0001 #41): makes sure that the pending update can be installed. `Ok` means
    /// the app is to close now, release the devices and call [`Self::install_pending`]; no check starts any more. A
    /// pending update that is stale or fails verification is removed, and the status says so.
    pub fn prepare_install(&self) -> Result<(), InstallOutcome> {
        if !self.enabled {
            return Err(InstallOutcome::Disabled);
        }
        let Some(running) = self.claim() else {
            tracing::info!("update now: a check is running; not installing");
            return Err(InstallOutcome::Busy);
        };
        match self.installable() {
            Ok((version, _)) => {
                tracing::info!(%version, "update now: closing to install the pending update");
                std::mem::forget(running);
                self.set_status(UpdateStatus::Installing { version });
                Ok(())
            }
            Err(outcome) => {
                match &outcome {
                    InstallOutcome::Stale => self.set_status(UpdateStatus::UpToDate),
                    InstallOutcome::Discarded(error) | InstallOutcome::Failed(error) => {
                        self.set_status(UpdateStatus::Failed { error: error.clone() })
                    }
                    _ => {}
                }
                Err(outcome)
            }
        }
    }

    fn clear_logged(&self) {
        if let Err(err) = self.store.clear() {
            tracing::warn!(%err, "cannot remove the pending update");
        }
    }
}

/// What this app reads of `latest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Release {
    version: [u64; 3],
    url: String,
    signature: String,
}

/// The release `manifest` announces for this platform; `Ok(None)` when it has none.
fn release(manifest: &Value) -> Result<Option<Release>, String> {
    let version = manifest["version"].as_str().unwrap_or_default();
    let version = parse_version(version).ok_or_else(|| format!("invalid version {version:?} announced"))?;
    let Some(target) = TARGETS
        .iter()
        .map(|t| &manifest["platforms"][t])
        .find(|t| t.is_object())
    else {
        return Ok(None);
    };
    match (target["url"].as_str(), target["signature"].as_str()) {
        (Some(url), Some(signature)) => Ok(Some(Release {
            version,
            url: url.to_owned(),
            signature: signature.to_owned(),
        })),
        _ => Err("the release has no address or no signature".to_owned()),
    }
}

/// `1.2.3`, also with a `v` before it.
fn parse_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.');
    let mut next = || {
        parts
            .next()
            .filter(|p| p.bytes().all(|b| b.is_ascii_digit()))?
            .parse::<u64>()
            .ok()
    };
    let version = [next()?, next()?, next()?];
    parts.next().is_none().then_some(version)
}

fn version_text(v: [u64; 3]) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}

/// Checks that `bytes` were signed with `key` as the installer of `release`.
fn verify_signature(key: &str, release: &Release, bytes: &[u8]) -> Result<(), String> {
    let key = PublicKey::from_base64(key).map_err(|err| format!("invalid public key: {err}"))?;
    let text = decode_base64(&release.signature)
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(|| "the signature is not readable".to_owned())?;
    let signature =
        Signature::decode(&text).map_err(|err| format!("the signature is not readable: {err}"))?;
    key.verify(bytes, &signature, true)
        .map_err(|err| format!("the signature does not match: {err}"))?;
    let signed = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .and_then(parse_version);
    if signed == Some(release.version) {
        Ok(())
    } else {
        Err("the signature is not for the announced version".to_owned())
    }
}

/// The bytes behind standard base64; whitespace is ignored.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0u32);
    for b in text.trim().trim_end_matches('=').bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    (held < 6).then_some(out)
}

/// [`UpdateBackend`] over the GitHub releases of this repository.
#[derive(Debug)]
pub struct Releases {
    /// The running version.
    current: [u64; 3],
}

impl Releases {
    fn new() -> Self {
        Self {
            current: parse_version(env!("CARGO_PKG_VERSION")).unwrap_or_default(),
        }
    }

    /// The release in `manifest` if it is newer than the running version.
    fn newer(&self, manifest: &Value) -> Result<Option<Release>, String> {
        Ok(release(manifest)?.filter(|r| r.version > self.current))
    }
}

impl UpdateBackend for Releases {
    fn check(&self) -> Result<Option<Announced>, String> {
        let body = match crate::fetch::get(ENDPOINT, "application/json", CHECK_TIMEOUT, MAX_MANIFEST)? {
            (200, body) => body,
            (204, _) => return Ok(None),
            (status, _) => return Err(format!("the update server answered with status {status}")),
        };
        let manifest: Value = serde_json::from_slice(&body)
            .map_err(|err| format!("the update server's answer is damaged: {err}"))?;
        Ok(self.newer(&manifest)?.map(|r| Announced {
            version: version_text(r.version),
            manifest,
        }))
    }

    fn download(&self, announced: &Announced) -> Result<Vec<u8>, String> {
        let release = self
            .newer(&announced.manifest)?
            .ok_or_else(|| format!("{} is no longer an update", announced.version))?;
        let accept = "application/octet-stream";
        let bytes = match crate::fetch::get(&release.url, accept, DOWNLOAD_TIMEOUT, MAX_INSTALLER)? {
            (200, bytes) => bytes,
            (status, _) => return Err(format!("the download server answered with status {status}")),
        };
        verify_signature(PUBLIC_KEY, &release, &bytes)?;
        Ok(bytes)
    }

    fn verify(&self, manifest: &Value, bytes: &[u8]) -> Result<Option<String>, String> {
        let Some(release) = self.newer(manifest)? else {
            return Ok(None);
        };
        verify_signature(PUBLIC_KEY, &release, bytes)?;
        Ok(Some(version_text(release.version)))
    }

    fn install(&self, installer: &Path, restart: &Restart) -> Result<(), String> {
        use std::os::windows::process::CommandExt as _;
        let mut command = std::process::Command::new(installer);
        // not in the app's own folder, which the installer replaces
        command.current_dir(std::env::temp_dir());
        for arg in installer_args(restart) {
            command.raw_arg(arg);
        }
        command.spawn().map(drop).map_err(|err| err.to_string())
    }
}

/// The installer's arguments: quiet, an update, and with `restart` start the app afterwards (`/R`) with its arguments
/// (`/ARGS` and each one escaped). Tauri's updater in versions up to 0.1.4 passes the same ones.
fn installer_args(restart: &Restart) -> Vec<String> {
    let mut out = vec!["/S".to_owned(), "/UPDATE".to_owned()];
    if let Restart::With(args) = restart {
        out.push("/R".to_owned());
        if !args.is_empty() {
            out.push("/ARGS".to_owned());
            out.extend(args.iter().map(|a| escape_nsis_arg(a)));
        }
    }
    out
}

/// Quotes an argument for the NSIS command line: quoted when it is empty or holds a
/// space, tab or `/` (so NSIS does not read it as an option), backslashes before a quote doubled and the quote
/// escaped.
fn escape_nsis_arg(arg: &str) -> String {
    let quote = arg.is_empty() || arg.contains([' ', '\t', '/']);
    let mut out = String::with_capacity(arg.len() + 2);
    if quote {
        out.push('"');
    }
    let mut backslashes = 0usize;
    for c in arg.chars() {
        if c == '\\' {
            backslashes += 1;
        } else {
            if c == '"' {
                // n backslashes before a quote become 2n + 1.
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
            }
            backslashes = 0;
        }
        out.push(c);
    }
    if quote {
        out.extend(std::iter::repeat_n('\\', backslashes));
        out.push('"');
    }
    out
}

/// The app's updater.
pub type AppUpdater = Updater<Releases>;

/// Creates the app's updater: enabled in release builds that can determine `%LOCALAPPDATA%`. Every status change is
/// passed to `listener`.
pub fn create(listener: impl Fn(&UpdateView) + Send + Sync + 'static) -> AppUpdater {
    let dir = updates_dir();
    let enabled = enabled_for_build() && dir.is_some();
    if !enabled_for_build() {
        tracing::info!("not an installed build: updates are off");
    } else if dir.is_none() {
        tracing::warn!("cannot determine the local data directory; updates are off");
    }
    let store = PendingStore::new(dir.unwrap_or_default());
    Updater::new(Releases::new(), store, enabled).with_listener(listener)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    use serde_json::json;

    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Check,
        Download(String),
        Verify(String),
        /// The bytes of the installer that was started.
        Install {
            installer: Vec<u8>,
            restart: Restart,
        },
    }

    /// Scripted backend. Manifests are `{"version": "..."}`; a package is valid when its bytes equal
    /// `valid_bytes` and its version is in `newer`.
    #[derive(Debug, Default)]
    struct Fake {
        calls: Mutex<Vec<Call>>,
        check: Mutex<Option<Result<Option<Announced>, String>>>,
        download: Mutex<Option<Result<Vec<u8>, String>>>,
        valid_bytes: Vec<u8>,
        newer: Vec<String>,
        install_error: Option<String>,
    }

    fn version_of(manifest: &Value) -> String {
        manifest["version"].as_str().unwrap_or_default().to_owned()
    }

    impl UpdateBackend for Fake {
        fn check(&self) -> Result<Option<Announced>, String> {
            self.calls.lock().push(Call::Check);
            self.check.lock().clone().unwrap_or(Ok(None))
        }
        fn download(&self, announced: &Announced) -> Result<Vec<u8>, String> {
            self.calls.lock().push(Call::Download(announced.version.clone()));
            self.download
                .lock()
                .clone()
                .unwrap_or_else(|| Err("offline".into()))
        }
        fn verify(&self, manifest: &Value, bytes: &[u8]) -> Result<Option<String>, String> {
            let version = version_of(manifest);
            self.calls.lock().push(Call::Verify(version.clone()));
            if !self.newer.contains(&version) {
                return Ok(None);
            }
            if bytes != self.valid_bytes.as_slice() {
                return Err("bad signature".into());
            }
            Ok(Some(version))
        }
        fn install(&self, installer: &Path, restart: &Restart) -> Result<(), String> {
            self.calls.lock().push(Call::Install {
                installer: fs::read(installer).expect("the installer is there"),
                restart: restart.clone(),
            });
            match &self.install_error {
                Some(err) => Err(err.clone()),
                None => Ok(()),
            }
        }
    }

    fn announced(version: &str) -> Announced {
        Announced {
            version: version.to_owned(),
            manifest: json!({ "version": version }),
        }
    }

    fn temp_store(name: &str) -> PendingStore {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "casecontrol-updater-test-{}-{}-{name}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        PendingStore::new(dir)
    }

    fn fake() -> Fake {
        Fake {
            valid_bytes: b"installer".to_vec(),
            newer: vec!["0.2.0".into(), "0.3.0".into()],
            ..Fake::default()
        }
    }

    fn updater(backend: Fake, store: &PendingStore) -> Updater<Fake> {
        Updater::new(backend, store.clone(), true)
    }

    fn calls(updater: &Updater<Fake>) -> Vec<Call> {
        updater.backend.calls.lock().clone()
    }

    /// A key made for these tests, and what it signed: `installer` as version 0.2.0, and once without a version.
    const TEST_KEY: &str = "RWTKaLmCdo87RSqjSLG7wF1UE2OIBfKmCgSs5I3LMUtCdokrdkBJxTPT";
    const SIGNED: &str = "\
        dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUS2FMbUNkbzg3UldXM0J0cEM0dnRq\
        eWdlMGg4UXp2N3g1REJ2WmdNUHhOYjk5dVl4c1VtQUdnUmdhVU1CVVRxMVN6djZNcWlPaXVqL1p4RkFlem4zM1gyQ1FTVEFhVkE0\
        PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MTU0MTkzCWZpbGU6c2V0dXAuYmluCXZlcnNpb246MC4yLjAKSVFnUUYx\
        R29TSFpMVitGR0N6d1AwOUx5WWhhSXRwWkdJcGtTdnNDNE42TzY5NjZrZUh6a2ZUMUNmSm5HaXU1VjZGamNJLzdYc1UxNlFSRk1K\
        Z0U3RHc9PQo=";
    const UNVERSIONED: &str = "\
        dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUS2FMbUNkbzg3UlRpOUhtTlFsdXBL\
        SGs5dnhYRzJIRVdyTFZkSzlRcm5TK3B2aTJsSnlFcDBXRTdtR001WXdFdG9GVjBuY3NxZU1sRmJWTjV6WmNpVHBYeEtVNkNIZXdv\
        PQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MTU0MTkzCWZpbGU6c2V0dXAuYmluCmY0NmhzRjF1MHBLcWFnSTU5WXRh\
        VFRNc1ZlNkh0b0lBdnU2MVRIczZGbGM5OUF2c05XQWZEMXBEMjhTWnlBb203KzdJN29WbzZUVGRHSnFxNkl2YkFRPT0K";

    fn manifest(version: &str, signature: &str) -> Value {
        json!({
            "version": version,
            "platforms": {
                "windows-x86_64": { "url": "https://example.com/other", "signature": "" },
                "windows-x86_64-nsis": { "url": "https://example.com/setup.exe", "signature": signature },
            },
        })
    }

    #[test]
    fn the_app_trusts_only_the_release_key() {
        assert!(PublicKey::from_base64(PUBLIC_KEY).is_ok());
        assert_eq!(
            ENDPOINT,
            "https://github.com/mkj777/CaseControl/releases/latest/download/latest.json"
        );
        // The key id (415776BB651163F2, little endian) follows the two letters of the algorithm.
        let raw = decode_base64(PUBLIC_KEY).expect("base64");
        assert_eq!(raw[2..10], 0x4157_76BB_6511_63F2_u64.to_le_bytes());
        let release = release(&manifest("0.2.0", SIGNED)).expect("valid").expect("ours");
        assert!(verify_signature(PUBLIC_KEY, &release, b"installer").is_err());
    }

    #[test]
    fn a_signature_covers_the_installer_and_its_version() {
        let check = |version, signature, bytes: &[u8]| {
            let release = release(&manifest(version, signature))
                .expect("valid")
                .expect("ours");
            verify_signature(TEST_KEY, &release, bytes)
        };
        assert_eq!(check("0.2.0", SIGNED, b"installer"), Ok(()));
        assert_eq!(check("v0.2.0", SIGNED, b"installer"), Ok(()));
        assert!(check("0.2.0", SIGNED, b"another installer").is_err());
        assert!(
            check("0.3.0", SIGNED, b"installer").is_err(),
            "an old installer as a new one"
        );
        assert!(check("0.2.0", UNVERSIONED, b"installer").is_err());
        assert!(check("0.2.0", "not base64!", b"installer").is_err());
        assert!(check("0.2.0", "", b"installer").is_err());
    }

    #[test]
    fn a_release_is_read_like_older_versions_read_it() {
        let found = release(&manifest("v0.2.0", "sig")).expect("valid").expect("ours");
        assert_eq!(found.version, [0, 2, 0]);
        assert_eq!(
            found.url, "https://example.com/setup.exe",
            "the entry for this kind of installer"
        );
        let general = json!({ "version": "0.2.0", "platforms": {
            "windows-x86_64": { "url": "https://example.com/a", "signature": "s" } } });
        assert_eq!(
            release(&general).expect("valid").expect("ours").url,
            "https://example.com/a"
        );
        let other =
            json!({ "version": "0.2.0", "platforms": { "linux-x86_64": { "url": "x", "signature": "s" } } });
        assert_eq!(release(&other), Ok(None));
        for bad in [
            json!({}),
            json!({ "version": "soon", "platforms": {} }),
            json!({ "version": "0.2.0", "platforms": { "windows-x86_64": { "url": "https://example.com/a" } } }),
        ] {
            assert!(release(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert_eq!(parse_version("0.1.4"), Some([0, 1, 4]));
        assert_eq!(parse_version(" v1.20.3 "), Some([1, 20, 3]));
        assert!(parse_version("0.10.0") > parse_version("0.9.9"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3-beta.1",
            "1..3",
            "+1.2.3",
        ] {
            assert_eq!(parse_version(bad), None, "{bad:?}");
        }
        let releases = Releases { current: [0, 2, 0] };
        assert_eq!(releases.newer(&manifest("0.2.0", "s")), Ok(None), "not newer");
        assert_eq!(
            releases.newer(&manifest("0.1.9", "s")),
            Ok(None),
            "never a downgrade"
        );
        assert!(matches!(releases.newer(&manifest("0.2.1", "s")), Ok(Some(_))));
        assert_ne!(Releases::new().current, [0, 0, 0]);
    }

    #[test]
    fn base64_is_decoded() {
        for (text, bytes) in [
            ("", &b""[..]),
            ("Zg==", b"f"),
            ("Zm8=", b"fo"),
            ("Zm9v", b"foo"),
            ("Zm9v\nYg==", b"foob"),
        ] {
            assert_eq!(decode_base64(text).as_deref(), Some(bytes), "{text:?}");
        }
        assert_eq!(decode_base64("+/8A"), Some(vec![0xFB, 0xFF, 0x00]));
        for bad in ["Z", "Zm9vY", "Zm-v", "Zg==x"] {
            assert_eq!(decode_base64(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn interval_is_six_hours() {
        assert_eq!(CHECK_INTERVAL, Duration::from_secs(21_600));
    }

    #[test]
    fn test_builds_are_debug_builds_without_updates() {
        // Tests compile with debug assertions, like `cargo build`.
        assert!(!enabled_for_build());
    }

    #[test]
    fn disabled_updater_never_touches_the_backend_or_store() {
        let store = temp_store("disabled");
        store.save(&announced("0.2.0"), b"installer").expect("save");
        let updater = Updater::new(fake(), store.clone(), false);
        assert_eq!(updater.check_once(), CheckOutcome::Disabled);
        assert_eq!(updater.install_pending(&Restart::No), InstallOutcome::Disabled);
        assert_eq!(updater.prepare_install(), Err(InstallOutcome::Disabled));
        assert!(calls(&updater).is_empty());
        assert_eq!(store.pending_version().as_deref(), Some("0.2.0"));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn up_to_date_downloads_nothing() {
        let store = temp_store("uptodate");
        let updater = updater(fake(), &store);
        assert_eq!(updater.check_once(), CheckOutcome::UpToDate);
        assert_eq!(calls(&updater), vec![Call::Check]);
        assert_eq!(store.pending_version(), None);
    }

    #[test]
    fn newer_release_is_downloaded_and_pending() {
        let store = temp_store("download");
        let backend = fake();
        *backend.check.lock() = Some(Ok(Some(announced("0.2.0"))));
        *backend.download.lock() = Some(Ok(b"installer".to_vec()));
        let updater = updater(backend, &store);
        assert_eq!(updater.check_once(), CheckOutcome::Downloaded("0.2.0".into()));
        assert_eq!(store.pending_version().as_deref(), Some("0.2.0"));
        let pending = store.load().expect("load").expect("pending");
        assert_eq!(pending.bytes, b"installer");
        assert_eq!(pending.announced, announced("0.2.0"));

        // The next check finds the same version and does not download again.
        assert_eq!(updater.check_once(), CheckOutcome::AlreadyPending("0.2.0".into()));
        assert_eq!(
            calls(&updater),
            vec![Call::Check, Call::Download("0.2.0".into()), Call::Check]
        );
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn an_even_newer_release_replaces_the_pending_one() {
        let store = temp_store("replace");
        store.save(&announced("0.2.0"), b"old").expect("save");
        let backend = fake();
        *backend.check.lock() = Some(Ok(Some(announced("0.3.0"))));
        *backend.download.lock() = Some(Ok(b"installer".to_vec()));
        let updater = updater(backend, &store);
        assert_eq!(updater.check_once(), CheckOutcome::Downloaded("0.3.0".into()));
        let pending = store.load().expect("load").expect("pending");
        assert_eq!(pending.announced.version, "0.3.0");
        assert_eq!(pending.bytes, b"installer");
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn failures_are_reported_and_keep_nothing() {
        let store = temp_store("fail");
        let backend = fake();
        *backend.check.lock() = Some(Err("offline".into()));
        let updater = updater(backend, &store);
        assert_eq!(updater.check_once(), CheckOutcome::Failed("offline".into()));

        *updater.backend.check.lock() = Some(Ok(Some(announced("0.2.0"))));
        *updater.backend.download.lock() = Some(Err("bad signature".into()));
        assert_eq!(updater.check_once(), CheckOutcome::Failed("bad signature".into()));
        assert_eq!(store.pending_version(), None);

        // The next interval succeeds.
        *updater.backend.download.lock() = Some(Ok(b"installer".to_vec()));
        assert_eq!(updater.check_once(), CheckOutcome::Downloaded("0.2.0".into()));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn nothing_pending_installs_nothing() {
        let store = temp_store("nothing");
        let updater = updater(fake(), &store);
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::NothingPending
        );
        assert!(calls(&updater).is_empty());
    }

    #[test]
    fn pending_update_installs_on_quit_without_restart() {
        let store = temp_store("quit");
        store.save(&announced("0.2.0"), b"installer").expect("save");
        let updater = updater(fake(), &store);
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Installing("0.2.0".into())
        );
        assert_eq!(
            calls(&updater),
            vec![
                Call::Verify("0.2.0".into()),
                Call::Install {
                    installer: b"installer".to_vec(),
                    restart: Restart::No
                }
            ]
        );
        // Kept until the installer really installed it, but marked: if that
        // installer did not install it, the next attempt removes it instead of starting it again.
        assert_eq!(store.pending_version().as_deref(), Some("0.2.0"));
        assert!(store.attempted());
        assert!(matches!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Failed(_)
        ));
        assert_eq!(store.pending_version(), None);
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::NothingPending
        );
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn pending_update_installs_on_start_with_restart() {
        let store = temp_store("start");
        store.save(&announced("0.3.0"), b"installer").expect("save");
        let updater = updater(fake(), &store);
        let restart = Restart::With(vec!["--hidden".into()]);
        assert_eq!(
            updater.install_pending(&restart),
            InstallOutcome::Installing("0.3.0".into())
        );
        assert_eq!(
            calls(&updater).last(),
            Some(&Call::Install {
                installer: b"installer".to_vec(),
                restart
            })
        );
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn already_installed_pending_update_is_removed() {
        let store = temp_store("stale");
        store.save(&announced("0.1.0"), b"installer").expect("save");
        let updater = updater(fake(), &store);
        assert_eq!(updater.install_pending(&Restart::No), InstallOutcome::Stale);
        assert_eq!(store.pending_version(), None);
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn tampered_pending_update_is_removed_not_installed() {
        let store = temp_store("tampered");
        store.save(&announced("0.2.0"), b"evil").expect("save");
        let updater = updater(fake(), &store);
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Discarded("bad signature".into())
        );
        assert_eq!(store.pending_version(), None);
        assert!(!calls(&updater).iter().any(|c| matches!(c, Call::Install { .. })));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn damaged_pending_files_are_removed() {
        let store = temp_store("damaged");
        fs::create_dir_all(store.dir()).expect("dir");
        fs::write(store.dir().join(PENDING_JSON), b"{not json").expect("write");
        let updater = updater(fake(), &store);
        assert!(matches!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Discarded(_)
        ));
        assert!(!store.dir().join(PENDING_JSON).exists());

        // A marker without its installer is damaged too.
        fs::write(
            store.dir().join(PENDING_JSON),
            serde_json::to_vec(&announced("0.2.0")).expect("json"),
        )
        .expect("write");
        assert!(matches!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Discarded(_)
        ));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn failed_installer_start_does_not_loop() {
        let store = temp_store("installfail");
        store.save(&announced("0.2.0"), b"installer").expect("save");
        let backend = Fake {
            install_error: Some("access denied".into()),
            ..fake()
        };
        let updater = updater(backend, &store);
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::Failed("access denied".into())
        );
        // Removed when the installer did not start, so the next start does not try again.
        assert_eq!(
            updater.install_pending(&Restart::No),
            InstallOutcome::NothingPending
        );
        let _ = fs::remove_dir_all(store.dir());
    }

    /// An updater whose listener records every status it is told about.
    fn recording(backend: Fake, store: &PendingStore) -> (Updater<Fake>, Arc<Mutex<Vec<UpdateView>>>) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let updater = updater(backend, store).with_listener(move |view| sink.lock().push(view.clone()));
        (updater, seen)
    }

    fn statuses(seen: &Mutex<Vec<UpdateView>>) -> Vec<UpdateStatus> {
        seen.lock().iter().map(|v| v.status.clone()).collect()
    }

    fn ready(version: &str) -> UpdateStatus {
        UpdateStatus::Ready {
            version: version.into(),
        }
    }

    #[test]
    fn status_starts_idle_disabled_or_ready() {
        let store = temp_store("status-start");
        assert_eq!(updater(fake(), &store).view().status, UpdateStatus::Idle);
        let disabled = Updater::new(fake(), store.clone(), false);
        assert_eq!(
            disabled.view(),
            UpdateView {
                status: UpdateStatus::Disabled {
                    reason: DISABLED_REASON.into()
                },
                pending: None,
            }
        );
        store.save(&announced("0.2.0"), b"installer").expect("save");
        let view = updater(fake(), &store).view();
        assert_eq!(view.status, ready("0.2.0"));
        assert_eq!(view.pending.as_deref(), Some("0.2.0"));
        let _ = fs::remove_dir_all(store.dir());
    }

    /// The start path removes a pending update that is stale or invalid: the page then shows idle, never a "ready"
    /// for an update that is gone.
    #[test]
    fn start_install_that_removes_the_update_shows_idle_not_ready() {
        for (version, bytes) in [("0.1.0", &b"installer"[..]), ("0.2.0", &b"evil"[..])] {
            let store = temp_store("status-start-stale");
            store.save(&announced(version), bytes).expect("save");
            let (updater, seen) = recording(fake(), &store);
            assert_eq!(updater.view().status, ready(version));
            let outcome = updater.install_pending(&Restart::No);
            assert!(
                matches!(outcome, InstallOutcome::Stale | InstallOutcome::Discarded(_)),
                "{outcome:?}"
            );
            assert_eq!(
                updater.view(),
                UpdateView {
                    status: UpdateStatus::Idle,
                    pending: None
                }
            );
            assert!(seen.lock().is_empty());
            let _ = fs::remove_dir_all(store.dir());
        }
    }

    #[test]
    fn status_up_to_date() {
        let store = temp_store("status-uptodate");
        let (updater, seen) = recording(fake(), &store);
        assert_eq!(updater.check_once(), CheckOutcome::UpToDate);
        assert_eq!(
            statuses(&seen),
            vec![UpdateStatus::Checking, UpdateStatus::UpToDate]
        );
        assert_eq!(updater.view().pending, None);
    }

    #[test]
    fn status_downloading_then_ready() {
        let store = temp_store("status-download");
        let backend = fake();
        *backend.check.lock() = Some(Ok(Some(announced("0.2.0"))));
        *backend.download.lock() = Some(Ok(b"installer".to_vec()));
        let (updater, seen) = recording(backend, &store);
        assert_eq!(updater.check_once(), CheckOutcome::Downloaded("0.2.0".into()));
        assert_eq!(
            statuses(&seen),
            vec![
                UpdateStatus::Checking,
                UpdateStatus::Downloading {
                    version: "0.2.0".into()
                },
                ready("0.2.0"),
            ]
        );
        assert_eq!(
            seen.lock().last().and_then(|v| v.pending.clone()).as_deref(),
            Some("0.2.0")
        );

        // A second check finds it already downloaded: ready again, no download.
        seen.lock().clear();
        assert_eq!(updater.check_once(), CheckOutcome::AlreadyPending("0.2.0".into()));
        assert_eq!(statuses(&seen), vec![UpdateStatus::Checking, ready("0.2.0")]);

        // The pending update disappears (removed elsewhere): the view follows the store, no stale "ready".
        store.clear().expect("clear");
        assert_eq!(updater.view().status, UpdateStatus::UpToDate);
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn status_failed_keeps_a_pending_update_installable() {
        let store = temp_store("status-fail");
        let backend = fake();
        *backend.check.lock() = Some(Err("offline".into()));
        let (updater, seen) = recording(backend, &store);
        assert_eq!(updater.check_once(), CheckOutcome::Failed("offline".into()));
        assert_eq!(
            statuses(&seen),
            vec![
                UpdateStatus::Checking,
                UpdateStatus::Failed {
                    error: "offline".into()
                }
            ]
        );

        // Failed download of a newer version while an older one is pending: the old one stays installable.
        store.save(&announced("0.2.0"), b"installer").expect("save");
        *updater.backend.check.lock() = Some(Ok(Some(announced("0.3.0"))));
        *updater.backend.download.lock() = Some(Err("bad signature".into()));
        assert_eq!(updater.check_once(), CheckOutcome::Failed("bad signature".into()));
        let view = updater.view();
        assert_eq!(
            view.status,
            UpdateStatus::Failed {
                error: "bad signature".into()
            }
        );
        assert_eq!(view.pending.as_deref(), Some("0.2.0"));

        // Up to date with something still pending: it shows as ready.
        *updater.backend.check.lock() = Some(Ok(None));
        assert_eq!(updater.check_once(), CheckOutcome::UpToDate);
        assert_eq!(updater.view().status, ready("0.2.0"));
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn a_running_check_is_not_started_twice() {
        let store = temp_store("status-running");
        let (updater, seen) = recording(fake(), &store);
        let guard = updater.claim().expect("free");
        assert_eq!(updater.check_once(), CheckOutcome::AlreadyRunning);
        assert_eq!(updater.prepare_install(), Err(InstallOutcome::Busy));
        assert!(calls(&updater).is_empty());
        assert!(seen.lock().is_empty(), "nothing started, nothing reported");
        drop(guard);
        assert_eq!(updater.check_once(), CheckOutcome::UpToDate);
        // The flag is free again after a check.
        assert!(updater.claim().is_some());
    }

    #[test]
    fn a_check_blocks_a_concurrent_check() {
        /// A backend whose check waits until the test lets it go.
        #[derive(Debug)]
        struct Slow {
            entered: std::sync::mpsc::SyncSender<()>,
            release: Mutex<std::sync::mpsc::Receiver<()>>,
            checks: AtomicUsize,
        }
        impl UpdateBackend for Slow {
            fn check(&self) -> Result<Option<Announced>, String> {
                self.checks.fetch_add(1, Ordering::SeqCst);
                let _ = self.entered.send(());
                let _ = self.release.lock().recv();
                Ok(None)
            }
            fn download(&self, _: &Announced) -> Result<Vec<u8>, String> {
                Err("unused".into())
            }
            fn verify(&self, _: &Value, _: &[u8]) -> Result<Option<String>, String> {
                Ok(None)
            }
            fn install(&self, _: &Path, _: &Restart) -> Result<(), String> {
                Ok(())
            }
        }
        let (entered_tx, entered_rx) = std::sync::mpsc::sync_channel(1);
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let store = temp_store("status-concurrent");
        let updater = Arc::new(Updater::new(
            Slow {
                entered: entered_tx,
                release: Mutex::new(release_rx),
                checks: AtomicUsize::new(0),
            },
            store,
            true,
        ));
        let background = {
            let updater = updater.clone();
            std::thread::spawn(move || updater.check_once())
        };
        entered_rx.recv().expect("background check started");
        assert_eq!(updater.view().status, UpdateStatus::Checking);
        // "Check for updates" while the background check runs.
        assert_eq!(updater.check_once(), CheckOutcome::AlreadyRunning);
        release_tx.send(()).expect("release");
        assert_eq!(background.join().expect("join"), CheckOutcome::UpToDate);
        assert_eq!(updater.backend.checks.load(Ordering::SeqCst), 1);
        assert_eq!(updater.view().status, UpdateStatus::UpToDate);
    }

    #[test]
    fn update_now_makes_sure_first_and_installs_after_the_app_closed() {
        let store = temp_store("status-install");
        store.save(&announced("0.2.0"), b"installer").expect("save");
        let (updater, seen) = recording(fake(), &store);
        let installing = UpdateStatus::Installing {
            version: "0.2.0".into(),
        };
        assert_eq!(updater.prepare_install(), Ok(()));
        assert_eq!(
            calls(&updater),
            vec![Call::Verify("0.2.0".into())],
            "nothing started yet"
        );
        assert_eq!(statuses(&seen), vec![installing.clone()]);
        assert!(!store.attempted());
        // While the app closes, no check starts and the button does nothing.
        assert_eq!(updater.check_once(), CheckOutcome::AlreadyRunning);
        assert_eq!(updater.prepare_install(), Err(InstallOutcome::Busy));

        // The devices are released: now the installer starts, from bytes that were verified again.
        let restart = Restart::With(vec!["--other".into()]);
        assert_eq!(
            updater.install_pending(&restart),
            InstallOutcome::Installing("0.2.0".into())
        );
        assert_eq!(
            calls(&updater)[1..],
            [
                Call::Verify("0.2.0".into()),
                Call::Install {
                    installer: b"installer".to_vec(),
                    restart
                }
            ]
        );
        // Not deleted before the installer did its work; only marked.
        assert_eq!(store.pending_version().as_deref(), Some("0.2.0"));
        assert!(store.attempted());
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn update_now_failures_show_in_the_status() {
        // A tampered update is removed; the app stays open.
        let store = temp_store("status-install-fail");
        store.save(&announced("0.2.0"), b"evil").expect("save");
        let (updater, seen) = recording(fake(), &store);
        let bad = InstallOutcome::Discarded("bad signature".into());
        assert_eq!(updater.prepare_install(), Err(bad));
        assert_eq!(
            statuses(&seen),
            vec![UpdateStatus::Failed {
                error: "bad signature".into()
            }]
        );
        assert_eq!(updater.view().pending, None);

        // An update that is no longer newer: up to date.
        store.save(&announced("0.1.0"), b"installer").expect("save");
        let (updater, seen) = recording(fake(), &store);
        assert_eq!(updater.view().status, ready("0.1.0"));
        assert_eq!(updater.prepare_install(), Err(InstallOutcome::Stale));
        assert_eq!(statuses(&seen), vec![UpdateStatus::UpToDate]);
        assert_eq!(updater.view().status, UpdateStatus::UpToDate);

        // Nothing pending: nothing happens, and the updater is free for the next check.
        assert_eq!(updater.prepare_install(), Err(InstallOutcome::NothingPending));
        assert_eq!(updater.check_once(), CheckOutcome::UpToDate);

        // An installer that ran before without installing the update is not started again.
        store.save(&announced("0.2.0"), b"installer").expect("save");
        store.mark_attempted().expect("mark");
        assert!(matches!(
            updater.prepare_install(),
            Err(InstallOutcome::Failed(_))
        ));
        assert!(matches!(updater.view().status, UpdateStatus::Failed { .. }));
        assert_eq!(store.pending_version(), None);
        let _ = fs::remove_dir_all(store.dir());
    }

    #[test]
    fn installer_arguments_are_those_older_versions_pass() {
        assert_eq!(installer_args(&Restart::No), ["/S", "/UPDATE"]);
        assert_eq!(
            installer_args(&Restart::With(Vec::new())),
            ["/S", "/UPDATE", "/R"]
        );
        assert_eq!(
            installer_args(&Restart::With(vec![
                "--other".into(),
                "two words".into(),
                "a/b".into(),
                String::new()
            ])),
            [
                "/S",
                "/UPDATE",
                "/R",
                "/ARGS",
                "--other",
                "\"two words\"",
                "\"a/b\"",
                "\"\""
            ]
        );
        // Quotes inside: backslashes before a quote doubled plus one; trailing backslashes doubled when quoted.
        assert_eq!(escape_nsis_arg(r#"say"hi"#), r#"say\"hi"#);
        assert_eq!(escape_nsis_arg(r#"a\"b"#), r#"a\\\"b"#);
        assert_eq!(escape_nsis_arg(r"C:\dir with space\"), r#""C:\dir with space\\""#);
        assert_eq!(escape_nsis_arg(r"C:\plain"), r"C:\plain");
    }

    #[test]
    fn store_save_load_clear_round_trip() {
        let store = temp_store("store");
        assert_eq!(store.load().expect("load"), None);
        store.save(&announced("0.2.0"), b"abc").expect("save");
        assert_eq!(
            store.load().expect("load"),
            Some(Pending {
                announced: announced("0.2.0"),
                bytes: b"abc".to_vec()
            })
        );
        assert!(!store.dir().join("pending.tmp").exists());
        let installer = store.write_installer(b"abc").expect("write");
        assert_eq!(fs::read(&installer).expect("read"), b"abc");
        store.clear().expect("clear");
        store.clear().expect("clear twice");
        assert_eq!(store.load().expect("load"), None);
        assert!(!installer.exists());
        let _ = fs::remove_dir_all(store.dir());
    }
}
