//! The app apart from its window: what it knows, the threads that work beside the window, and the way back to it.
//!
//! The window's thread never waits for a device, a file or another program. What takes time is a [`Core::job`]: a
//! thread that does one thing, sends the result to the window and ends. Nothing runs while nothing happens: besides the
//! window's thread there is only the *keeper*, which owns the devices ([`Core::start`]) and sleeps until a profile has
//! to be saved or the app ends, and the engine's own threads, which sleep until a device has something to do.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};

use cc_ui::window::Waker;
use parking_lot::Mutex;

use crate::house::House;
use crate::state::AppState;
use crate::ui::App;
use crate::updater::AppUpdater;

/// Something for the window's thread to do with the app.
pub type News = Box<dyn FnOnce(&mut App) + Send>;

#[derive(Default)]
struct Mail {
    news: Mutex<Vec<News>>,
    devices_changed: AtomicBool,
    waker: OnceLock<Waker>,
}

/// The way from any thread to the window.
#[derive(Clone, Default)]
pub struct Link(Arc<Mail>);

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Link").finish_non_exhaustive()
    }
}

impl Link {
    /// Calls `news` with the app on the window's thread, soon.
    pub fn tell(&self, news: impl FnOnce(&mut App) + Send + 'static) {
        self.0.news.lock().push(Box::new(news));
        self.wake();
    }

    /// What was told since the last call.
    pub fn take_news(&self) -> Vec<News> {
        std::mem::take(&mut self.0.news.lock())
    }

    /// Something about the devices is different. A window on screen reads them again; a hidden one is woken once and
    /// reads them when it is shown.
    pub fn devices_changed(&self) {
        if !self.0.devices_changed.swap(true, Ordering::AcqRel) {
            self.wake();
        }
    }

    /// Whether the devices changed since the last call.
    pub fn take_devices_changed(&self) -> bool {
        self.0.devices_changed.swap(false, Ordering::AcqRel)
    }

    /// Names the window. What was told before arrives now.
    pub fn connect(&self, waker: Waker) {
        let _ = self.0.waker.set(waker);
        self.wake();
    }

    fn wake(&self) {
        if let Some(waker) = self.0.waker.get() {
            waker.wake();
        }
    }
}

/// How the app ends. Decided on the window's thread; carried out by [`crate::run`] once the window is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Exit {
    /// Quit: a pending update is installed, and the app stays closed.
    #[default]
    Quit,
    /// "Update now": the pending update is installed, and the new version starts.
    Update,
    /// The uninstaller asked, or the session ends: nothing is installed.
    Leave,
}

/// See the module's description.
#[derive(Debug)]
pub struct Core {
    /// Settings, profiles and devices.
    pub state: AppState,
    /// The updates.
    pub updater: AppUpdater,
    /// The connection to Home Assistant.
    pub house: House,
    link: Link,
    exit: Mutex<Exit>,
    keeper: Mutex<Option<JoinHandle<()>>>,
    for_uninstall: AtomicBool,
    /// Jobs run at once in the calling thread (tests).
    inline: bool,
}

impl Core {
    /// A core over `state` that reaches the window through `link`.
    pub fn new(state: AppState, updater: AppUpdater, link: Link) -> Arc<Self> {
        Arc::new(Self {
            state,
            updater,
            house: House::default(),
            link,
            exit: Mutex::default(),
            keeper: Mutex::default(),
            for_uninstall: AtomicBool::new(false),
            inline: false,
        })
    }

    /// [`Core::new`] whose jobs are done when [`Core::job`] returns, for tests without a window.
    #[cfg(test)]
    pub fn inline(state: AppState, updater: AppUpdater) -> Arc<Self> {
        let mut core = Self::new(state, updater, Link::default());
        Arc::get_mut(&mut core).expect("not shared yet").inline = true;
        core
    }

    /// The way to the window.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// Runs `work` on a thread of its own and then `done` with its result on the window's thread.
    pub fn job<T: Send + 'static>(
        self: &Arc<Self>,
        name: &'static str,
        work: impl FnOnce(&Self) -> T + Send + 'static,
        done: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let core = self.clone();
        let run = move || {
            let result = work(&core);
            core.link.tell(move |app| done(app, result));
        };
        if self.inline {
            run();
        } else {
            spawn(name, run);
        }
    }

    /// Starts the keeper: it takes the device lock, opens the engine and lets another thread look for the devices
    /// (which can take seconds), saves the active profile after changes, and lets go of the devices at the end.
    /// `found` is called on the window's thread when the first look is over.
    pub fn start(self: &Arc<Self>, found: impl FnOnce(&mut App) + Send + 'static) {
        let core = self.clone();
        let keeper = spawn("cc-keeper", move || {
            let link = core.link.clone();
            core.state.open_engine(move |_| link.devices_changed());
            core.link.devices_changed();
            let looking = core.clone();
            spawn("cc-detect", move || {
                looking.state.detect();
                looking.link.devices_changed();
                looking.link.tell(found);
            });
            core.state.run_autosave();
            core.state.shut_down(core.for_uninstall.load(Ordering::Acquire));
        });
        *self.keeper.lock() = Some(keeper);
    }

    /// Lets go of the devices as [`crate::power`] says and waits until that is done. Only the first call does
    /// anything. `for_uninstall`: see [`AppState::shut_down`].
    pub fn stop(&self, for_uninstall: bool) {
        self.for_uninstall.fetch_or(for_uninstall, Ordering::AcqRel);
        self.house.stop(false);
        self.state.stop_autosave();
        // the lock is held until the keeper has ended, so that whoever calls second waits as well
        if let Some(keeper) = self.keeper.lock().take()
            && keeper.join().is_err()
        {
            tracing::error!("the device thread ended with a panic");
        }
    }

    /// How the app ends once its window is gone.
    pub fn exit(&self) -> Exit {
        *self.exit.lock()
    }

    /// Says how the app is to end.
    pub fn set_exit(&self, exit: Exit) {
        *self.exit.lock() = exit;
    }
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) -> JoinHandle<()> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(run)
        .expect("Windows has no room for another thread")
}
