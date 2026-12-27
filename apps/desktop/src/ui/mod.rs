//! The interface: the panel next to the clock with its views, and the icon in the notification area (ADR 0001 #50).
//!
//! [`App`] lives on the window's thread. Its `view` describes what is on screen from what it knows; nothing is drawn or
//! computed while nothing changes. What takes time runs as a [`Core::job`] whose result comes back as a call to the
//! app. While the panel is hidden there is no `view` at all, only this struct.

mod changes;
mod color;
mod facts;
mod home;
mod house;
mod leds;
mod model;
mod modes;
mod parts;
mod picker;
mod preview;
mod programs;
mod select;
mod settings;
mod tiles;
#[cfg(test)]
mod tour;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cc_core::DeviceId;
use cc_system::session_end::{self, SessionMessage};
use cc_ui::tray::MenuItem;
use cc_ui::ui::{Command, Key, Ui, View};
use cc_ui::window::{self, Control, Session};

use self::changes::Changes;
use self::leds::Leds;
use self::modes::EffectEditor;
use self::picker::Picker;
use self::programs::Programs;
use self::settings::Settings;
use self::tiles::Tiles;
use crate::commands::{self, DeviceList};
use crate::conflicts::ConflictScan;
use crate::core::{Core, Exit};
use crate::profiles::{ProfileList, same_name};
use crate::state::AppState;
use crate::updater::UpdateView;

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Opened again within this time, the panel is where it was; later it starts at its first view.
const SAME_PLACE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Home,
    Leds(DeviceId),
    Settings,
    Programs,
}

/// What the app wants from its window; it happens when the window asks next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    Show,
    Quit,
}

/// See the module's description.
#[derive(Debug)]
pub struct App {
    core: Arc<Core>,
    // what the views show
    devices: Rc<DeviceList>,
    profiles: ProfileList,
    scan: Option<Rc<ConflictScan>>,
    update: UpdateView,
    /// The first look for devices is over.
    found: bool,
    since: Instant,
    scanning: bool,
    // where the user is
    page: Page,
    /// Where to go after this pass.
    go: Option<Page>,
    /// Counts the views that were opened, so that each starts at its top.
    visits: u64,
    /// The device the controls act on; none means everything.
    chosen: Option<DeviceId>,
    /// When the panel was closed.
    closed: Option<Instant>,
    // changes to the devices
    changes: Changes,
    /// Brightness before the light was turned off, of a device or (none) of everything.
    levels: BTreeMap<Option<DeviceId>, u8>,
    asking_to_save: Option<DeviceId>,
    /// What went wrong last, and what is done.
    error: Option<String>,
    notice: Option<String>,
    // the state of the views
    picker: Picker,
    effect: EffectEditor,
    tiles: Tiles,
    /// The devices that are left alone are shown.
    unfolded: bool,
    /// Devices that were left alone since the panel was opened: they stay in the list until it is closed.
    stay: BTreeSet<DeviceId>,
    leds: Option<Leds>,
    programs: Programs,
    settings: Settings,
    /// The view about programs opened by itself; that happens once.
    asked: bool,
    wish: Option<Wish>,
}

impl App {
    /// The app over `core`, at its first view.
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            devices: Rc::new(commands::device_list(&core.state)),
            profiles: commands::profiles(&core.state),
            scan: None,
            update: core.updater.view(),
            found: false,
            since: Instant::now(),
            scanning: false,
            page: Page::Home,
            go: None,
            visits: 0,
            chosen: None,
            closed: None,
            changes: Changes::default(),
            levels: BTreeMap::new(),
            asking_to_save: None,
            error: None,
            notice: None,
            picker: Picker::default(),
            effect: EffectEditor::default(),
            tiles: Tiles::default(),
            unfolded: false,
            stay: BTreeSet::new(),
            leds: None,
            programs: Programs::default(),
            settings: Settings::default(),
            asked: false,
            wish: None,
            core,
        }
    }

    // ---- from other threads -----------------------------------------------------------------------------------------

    /// Shows the panel (another instance was started).
    pub fn show(&mut self) {
        self.wish = Some(Wish::Show);
    }

    /// Ends the app.
    pub fn quit(&mut self) {
        self.wish = Some(Wish::Quit);
    }

    /// The first look for devices is over: the checks of a start follow, then the first look for an update.
    pub fn devices_found(&mut self) {
        self.found = true;
        self.read_devices();
        self.read_profiles();
        self.start_house();
        self.core.job("cc-start-checks", start_checks, |app, scan| {
            app.take_scan(scan);
            let suites = app.rival_suites();
            let ask = suites > 0 && !app.asked;
            tracing::info!(suites, ask, "checked for programs that compete for the devices");
            if ask {
                app.asked = true;
                app.open(Page::Programs);
                app.programs.by_itself = true;
                app.closed = Some(Instant::now());
                app.show();
            }
            app.check_for_updates();
        });
    }

    /// The updater has news.
    pub fn update_changed(&mut self, view: UpdateView) {
        self.update = view;
    }

    /// Hears what other threads told.
    fn hear(&mut self) {
        for news in self.core.link().take_news() {
            news(self);
        }
    }

    fn check_for_updates(&mut self) {
        if self.core.updater.enabled() {
            let check = |core: &Core| core.updater.check_once();
            self.core.job("cc-update", check, |app, outcome| {
                tracing::info!(?outcome, "checked for updates");
                app.update = app.core.updater.view();
            });
        }
    }

    // ---- what the views share ---------------------------------------------------------------------------------------

    fn read_devices(&mut self) {
        self.devices = Rc::new(commands::device_list(&self.core.state));
    }

    /// Reads one device again: after a change to it, when nothing else can have changed.
    fn read_device(&mut self, id: &DeviceId) {
        let Some(new) = self.core.state.engine().ok().and_then(|e| e.device(id)) else {
            return;
        };
        let all = &mut Rc::make_mut(&mut self.devices).devices;
        if let Some(old) = all.iter_mut().find(|d| d.description.info.id == *id) {
            *old = new;
        }
    }

    fn read_profiles(&mut self) {
        self.profiles = commands::profiles(&self.core.state);
        self.forget_tiles();
    }

    fn is_hidden(&self, id: &DeviceId) -> bool {
        self.devices.hidden.get(id).is_some_and(|h| h.device)
    }

    fn name_of(&self, id: &DeviceId) -> String {
        let device = self.devices.devices.iter().find(|d| d.description.info.id == *id);
        device.map_or_else(|| id.to_string(), |d| d.description.info.name.clone())
    }

    // ---- views ------------------------------------------------------------------------------------------------------

    fn open(&mut self, page: Page) {
        self.visits += 1;
        (self.error, self.notice, self.programs.by_itself) = (None, None, false);
        match &page {
            Page::Home => {}
            Page::Leds(id) => {
                self.choose(Some(id.clone()));
                self.leds = Some(Leds::new(id.clone()));
            }
            Page::Settings => self.open_settings(),
            Page::Programs => self.open_programs(),
        }
        self.page = page;
    }

    /// The keys that work everywhere, and the way to another view.
    fn travel(&mut self, ui: &mut Ui) {
        if ui.any_key(|k, _| k == Key::Back) && self.page != Page::Home {
            self.go = Some(Page::Home);
        }
        if ui.any_key(|k, _| k == Key::Escape) {
            if self.page == Page::Home {
                ui.command(Command::Close);
            } else {
                self.go = Some(Page::Home);
            }
        }
        if !ui.is_typing() && ui.any_key(|k, _| k == Key::Letter('z')) {
            self.undo();
        }
        if let Some(page) = self.go.take().filter(|p| *p != self.page) {
            self.open(page);
        }
    }

    // ---- the panel on screen ----------------------------------------------------------------------------------------

    /// Shows the panel: where it was, if that was just now.
    fn present(&mut self, win: &mut Control<'_>) {
        if !win.visible() {
            if self.closed.is_none_or(|t| t.elapsed() > SAME_PLACE) {
                self.open(Page::Home);
                self.choose(None);
                self.asking_to_save = None;
                self.tiles.stop_asking();
            }
            self.unfolded = false;
            self.stay.clear();
        }
        win.show();
    }

    fn dismiss(&mut self, win: &mut Control<'_>) {
        if win.visible() {
            self.closed = Some(Instant::now());
            self.notice = None;
        }
        win.hide();
    }
}

impl View for App {
    fn view(&mut self, ui: &mut Ui) {
        self.hear();
        if self.core.link().take_devices_changed() {
            self.read_devices();
        }
        self.travel(ui);
        match self.page {
            Page::Home => {
                self.home_keys(ui);
                self.home_page(ui);
            }
            Page::Leds(_) => self.leds_page(ui),
            Page::Settings => self.settings_page(ui),
            Page::Programs => self.programs_page(ui),
        }
        if self.go.is_some() {
            ui.refresh();
        }
        self.tell_house();
    }
}

// ---- the window -----------------------------------------------------------------------------------------------------

/// Ids of the entries of the icon's menu; profiles count up from the last one.
const SHOW: u32 = 1;
const RELEASE: u32 = 2;
const QUIT: u32 = 3;
const NO_PROFILES: u32 = 4;
const PROFILE: u32 = 100;

impl window::App for App {
    fn woken(&mut self, win: &mut Control<'_>) {
        self.hear();
        if self.core.house.is_on() {
            // a hidden panel reads the devices only when it is shown, but Home Assistant wants to know now
            if self.core.link().take_devices_changed() {
                self.read_devices();
            }
            self.tell_house();
        }
        match self.wish.take() {
            Some(Wish::Show) => self.present(win),
            Some(Wish::Quit) => win.quit(),
            None if !win.visible() => window::give_back_memory(),
            None => {}
        }
    }

    /// Closing hides the panel; the app goes on in the notification area.
    fn closing(&mut self, win: &mut Control<'_>) {
        self.dismiss(win);
    }

    /// A click next to the panel closes it, but not while it waits for something the user was asked in another
    /// window, such as Windows' permission prompt.
    fn left(&mut self, win: &mut Control<'_>) {
        if !self.programs.acting && !self.settings.before_sign_in {
            self.dismiss(win);
        }
    }

    fn tray_clicked(&mut self, win: &mut Control<'_>, open: bool) {
        if open {
            self.dismiss(win);
        } else {
            self.present(win);
        }
    }

    fn tray_menu(&mut self) -> Vec<MenuItem> {
        self.read_profiles();
        let entry = |id, label: &str| MenuItem::Entry {
            id,
            label: label.to_owned(),
            checked: false,
            enabled: true,
        };
        let active = self.profiles.active.as_deref();
        let mut items: Vec<_> = (PROFILE..)
            .zip(&self.profiles.names)
            .map(|(id, name)| MenuItem::Entry {
                id,
                label: name.clone(),
                checked: active.is_some_and(|a| same_name(a, name)),
                enabled: true,
            })
            .collect();
        if items.is_empty() {
            items.push(MenuItem::Entry {
                id: NO_PROFILES,
                label: "No profiles".to_owned(),
                checked: false,
                enabled: false,
            });
        }
        vec![
            entry(SHOW, "Open"),
            MenuItem::Menu {
                label: "Apply profile".to_owned(),
                items,
            },
            entry(RELEASE, "Release devices"),
            MenuItem::Line,
            entry(QUIT, "Quit"),
        ]
    }

    fn tray_chosen(&mut self, win: &mut Control<'_>, id: u32) {
        type Run = Box<dyn FnOnce(&AppState) -> Result<(), String> + Send>;
        let run: Run = match id {
            SHOW => return self.present(win),
            QUIT => return win.quit(),
            RELEASE => {
                self.remember(true);
                Box::new(|state| commands::release_all(state).map(|_| ()))
            }
            _ => {
                let i = id.wrapping_sub(PROFILE) as usize;
                let Some(name) = self.profiles.names.get(i).cloned() else {
                    return;
                };
                Box::new(move |state| tiles::switch_to(state, &name))
            }
        };
        // releasing can be undone, another profile cannot
        let profile = id != RELEASE;
        self.core.job(
            "cc-tray",
            move |core| run(&core.state),
            move |app, done| {
                if let Err(err) = done {
                    tracing::warn!(%err, "a choice in the icon's menu failed");
                }
                if profile {
                    app.forget_changes();
                }
                app.read_devices();
                app.read_profiles();
            },
        );
    }

    fn tick(&mut self, _win: &mut Control<'_>) {
        self.check_for_updates();
    }

    /// The devices are let go while Windows waits, because the process can be gone right after.
    fn session(&mut self, win: &mut Control<'_>, news: Session) {
        session_end::record(match news {
            Session::MayEnd(flags) => SessionMessage::Query { flags },
            Session::Ends(flags) => SessionMessage::End { ending: true, flags },
            Session::Stays(flags) => SessionMessage::End { ending: false, flags },
        });
        if let Session::Ends(_) = news {
            tracing::info!("the session ends");
            self.core.set_exit(Exit::Leave);
            self.core.stop(false);
            win.quit();
        }
    }
}

/// What is checked once after every start, beside the window: that the two tasks agree with the settings (ADR 0001
/// #42), that no request files were left behind, and which programs compete for the devices.
///
/// The tasks are left alone while the settings cannot be saved, so that an unreadable file never deletes one.
fn start_checks(core: &Core) -> ConflictScan {
    let state = &core.state;
    if state.settings_error().is_none() {
        {
            let _alone = state.boot_task_lock();
            if crate::autostart::manages_task() {
                commands::align_apply_before_sign_in(state, commands::read_boot_task_state());
            }
        }
        let _alone = state.autostart_lock();
        let on = state.settings().autostart;
        crate::autostart::sync_at_start(on, || {
            let off = state.update_settings(|s| {
                s.autostart = false;
                Ok(())
            });
            if let Err(err) = off {
                tracing::warn!(%err, "cannot save that autostart is off");
            }
        });
    }
    crate::elevated::sweep_stale_files();
    crate::conflict_actions::scan_and_keep(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app over the sample devices, with jobs that are done at once.
    pub fn app() -> App {
        let core = Core::inline(AppState::load(), crate::updater::create(|_| {}));
        let link = core.link().clone();
        core.state.open_engine(move |_| link.devices_changed());
        core.state.detect();
        let mut app = App::new(core);
        app.found = true;
        app
    }
}
