//! The interface: the frame of the window, the pages in it, and the icon in the notification area.
//!
//! [`App`] lives on the window's thread. Its `view` describes what is on screen from what it knows; nothing is drawn or
//! computed while nothing changes. What takes time runs as a [`Core::job`] whose result comes back as a call to the
//! app. While the window is hidden there is no `view` at all, only this struct.

mod brand;
mod color;
mod conflicts;
mod device;
mod lighting;
mod model;
mod modes;
mod parts;
mod picker;
mod preview;
mod profile_menu;
mod select;
mod settings;
mod startup;
#[cfg(test)]
mod tour;

use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cc_core::DeviceId;
use cc_system::session_end::{self, SessionMessage};
use cc_ui::icons;
use cc_ui::style::{Align, Justify, Style};
use cc_ui::theme::{self, ICON, LG, MD, RADIUS, SM};
use cc_ui::tray::MenuItem;
use cc_ui::ui::{Access, Command, Id, Key, Role, Ui, View};
use cc_ui::widgets::{self as w, Button, Tone};
use cc_ui::window::{self, Control, Session};

use self::conflicts::Conflicts;
use self::device::DevicePage;
use self::lighting::Lighting;
use self::profile_menu::ProfileMenu;
use self::settings::Settings;
use self::startup::StartDialog;
use crate::commands::{self, DeviceList};
use crate::conflicts::ConflictScan;
use crate::core::{Core, Exit};
use crate::profiles::{ProfileList, same_name};
use crate::state::AppState;
use crate::updater::UpdateView;

/// The version of this build.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Width of the sidebar with the line at its right.
const SIDEBAR: f32 = 220.0;
/// From this width of the window on the page has wide margins.
const ROOMY: f32 = 1100.0;
/// How long a message in the corner stays.
const TOAST: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Lighting,
    Device(DeviceId),
    Conflicts,
    Settings,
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
    // what the pages show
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
    back: Vec<Page>,
    forward: Vec<Page>,
    /// Where to go after this pass.
    go: Option<Page>,
    /// Counts the pages that were opened, so that each starts at its top.
    visits: u64,
    show_hidden_devices: bool,
    show_hidden_zones: bool,
    // the state of the pages
    lighting: Lighting,
    profile_menu: ProfileMenu,
    device: Option<DevicePage>,
    conflicts: Conflicts,
    settings: Settings,
    start_dialog: Option<StartDialog>,
    /// The start dialog came up by itself; that happens once.
    asked: bool,
    toast: Option<(String, Instant)>,
    wish: Option<Wish>,
}

impl App {
    /// The app over `core`, on the Lighting page.
    pub fn new(core: Arc<Core>) -> Self {
        Self {
            devices: Rc::new(commands::device_list(&core.state)),
            profiles: commands::profiles(&core.state),
            scan: None,
            update: core.updater.view(),
            found: false,
            since: Instant::now(),
            scanning: false,
            page: Page::Lighting,
            back: Vec::new(),
            forward: Vec::new(),
            go: None,
            visits: 0,
            show_hidden_devices: false,
            show_hidden_zones: false,
            lighting: Lighting::default(),
            profile_menu: ProfileMenu::default(),
            device: None,
            conflicts: Conflicts::default(),
            settings: Settings::default(),
            start_dialog: None,
            asked: false,
            toast: None,
            wish: None,
            core,
        }
    }

    // ---- from other threads -----------------------------------------------------------------------------------------

    /// Shows the window (another instance was started).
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
        self.core.job("cc-start-checks", start_checks, |app, scan| {
            let ask = !scan.startup.is_empty() && !app.asked;
            tracing::info!(
                programs = scan.startup.len(),
                ask,
                "checked for programs that compete for the devices"
            );
            app.take_scan(scan);
            if ask {
                app.asked = true;
                app.review();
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

    // ---- what the pages share ---------------------------------------------------------------------------------------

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
    }

    fn is_hidden(&self, id: &DeviceId) -> bool {
        self.devices.hidden.get(id).is_some_and(|h| h.device)
    }

    fn name_of(&self, id: &DeviceId) -> String {
        let device = self.devices.devices.iter().find(|d| d.description.info.id == *id);
        device.map_or_else(|| id.to_string(), |d| d.description.info.name.clone())
    }

    /// Shows a message in the corner for a while.
    fn say(&mut self, text: &str) {
        self.toast = Some((text.to_owned(), Instant::now() + TOAST));
    }

    /// Opens the start dialog with the programs of the last scan.
    fn review(&mut self) {
        if let Some(scan) = &self.scan {
            self.start_dialog = Some(StartDialog::new(&scan.startup));
        }
    }

    // ---- pages ------------------------------------------------------------------------------------------------------

    fn open(&mut self, page: Page) {
        self.visits += 1;
        match &page {
            Page::Lighting => self.lighting.open(),
            Page::Device(id) => self.open_device(&id.clone()),
            Page::Conflicts => self.open_conflicts(),
            Page::Settings => self.open_settings(),
        }
        self.page = page;
    }

    fn travel(&mut self, ui: &mut Ui) {
        let mut key = Key::Back;
        if ui.any_key(|k, _| {
            key = k;
            matches!(k, Key::Back | Key::Forward)
        }) {
            let (from, to) = if key == Key::Back {
                (&mut self.back, &mut self.forward)
            } else {
                (&mut self.forward, &mut self.back)
            };
            if let Some(page) = from.pop() {
                to.push(std::mem::replace(&mut self.page, page.clone()));
                self.open(page);
            }
        }
        if let Some(page) = self.go.take().filter(|p| *p != self.page) {
            self.back.push(self.page.clone());
            self.forward.clear();
            self.open(page);
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let bar = Style::col()
            .w(SIDEBAR)
            .rigid()
            .gap(24.0)
            .bg(theme::SURFACE)
            .line_right(theme::BORDER);
        ui.boxed(bar.pads(0.0, 0.0, 0.0, 24.0), |ui| {
            ui.boxed(
                Style::row()
                    .h(43.0)
                    .gap(8.0)
                    .pads(24.0, 16.0, 24.0, 0.0)
                    .caption(),
                |ui| {
                    brand::icon(ui);
                    // half a pixel up: that is the middle of the capitals
                    ui.boxed(Style::row().pads(0.0, 0.0, 0.0, 1.0), |ui| {
                        ui.text("CaseControl", LG.bold(), theme::TEXT);
                    });
                },
            );
            let nav = Access::new(Role::Navigation, "Pages");
            ui.told(Id::NONE, Style::col().gap(4.0).pad2(12.0, 0.0), nav, |ui| {
                for (page, icon, name) in [
                    (Page::Lighting, &icons::LIGHTBULB, "Lighting"),
                    (Page::Conflicts, &icons::SHIELD_ALERT, "Conflicts"),
                    (Page::Settings, &icons::SETTINGS, "Settings"),
                ] {
                    let here =
                        self.page == page || (page == Page::Lighting && matches!(self.page, Page::Device(_)));
                    let id = ui.id(("page", name));
                    if ui.clicked(id) {
                        self.go = Some(page);
                    }
                    let (color, fill) = if here || ui.hovered(id) {
                        (theme::TEXT, theme::RAISED)
                    } else {
                        (theme::TEXT_MUTED, theme::SURFACE)
                    };
                    let style = Style::row()
                        .h(theme::CONTROL)
                        .gap(8.0)
                        .pad2(12.0, 0.0)
                        .radius(RADIUS[1]);
                    let access = Access::new(Role::Link, name).current(here);
                    ui.told(id, style.bg(fill).click().focus(), access, |ui| {
                        // under the middle of the app's icon
                        ui.boxed(Style::row().size(brand::SIDE, ICON).rigid().center(), |ui| {
                            ui.icon(icon, ICON, color);
                        });
                        ui.text(name, MD, color);
                    });
                }
            });
            ui.spring();
            ui.boxed(Style::row().pad2(24.0, 0.0), |ui| {
                ui.text(&format!("v{VERSION}"), SM, theme::TEXT_MUTED);
            });
        });
    }

    /// The strip at the top that moves the window, with the window's own buttons.
    fn title_strip(ui: &mut Ui) {
        let strip = Style::row()
            .h(theme::TITLEBAR)
            .rigid()
            .justify(Justify::End)
            .caption();
        ui.boxed(strip, |ui| {
            if w::window_button(ui, "Minimise", &icons::MINUS, false) {
                ui.command(Command::Minimize);
            }
            let (name, icon) = if ui.maximized {
                ("Restore", &icons::COPY)
            } else {
                ("Maximise", &icons::SQUARE)
            };
            if w::window_button(ui, name, icon, true) {
                ui.command(Command::ToggleMaximize);
            }
            if w::window_button(ui, "Close", &icons::X, false) {
                ui.command(Command::Close);
            }
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        let window = ui.size().0;
        let side = if window >= ROOMY { 56.0 } else { 32.0 };
        let most = match self.page {
            Page::Lighting | Page::Device(_) => 1440.0,
            Page::Conflicts | Page::Settings => 760.0,
        };
        let width = (window - SIDEBAR - 2.0 * side).min(most);
        let id = ui.id(("page", self.visits));
        ui.named(
            id,
            Style::col().fill().scroll().pads(side, 40.0, side, 40.0),
            |ui| {
                ui.boxed(Style::col().w(width), |ui| {
                    self.autostart_hint(ui);
                    match self.page {
                        Page::Lighting => self.lighting_page(ui, width),
                        Page::Device(_) => self.device_page(ui, width),
                        Page::Conflicts => self.conflicts_page(ui, width),
                        Page::Settings => self.settings_page(ui),
                    }
                });
            },
        );
    }

    /// Stands above every page while a competing program still starts with Windows (ADR 0001 #31).
    fn autostart_hint(&mut self, ui: &mut Ui) {
        let Some(scan) = self.scan.clone().filter(|_| self.start_dialog.is_none()) else {
            return;
        };
        let names: Vec<_> = scan
            .startup
            .iter()
            .filter(|p| p.autostart_on)
            .map(|p| p.name.as_str())
            .collect();
        let (names, verb) = match names.split_last() {
            None => return,
            Some((last, [])) => ((*last).to_owned(), "starts"),
            Some((last, rest)) => (format!("{} and {last}", rest.join(", ")), "start"),
        };
        let text = format!("{names} {verb} with Windows and can take over your devices.");
        ui.boxed(Style::col().pads(0.0, 0.0, 0.0, 24.0), |ui| {
            w::notice_with(ui, Tone::Warning, &text, &[], |ui| {
                ui.boxed(Style::row(), |ui| {
                    if Button::new("Review").small().show(ui) {
                        self.review();
                    }
                });
            });
        });
    }

    fn show_toast(&mut self, ui: &mut Ui) {
        let Some((text, until)) = &self.toast else {
            return;
        };
        let until = *until;
        if ui.now() >= until || w::toast(ui, text) {
            self.toast = None;
        } else {
            ui.wake_at(until);
        }
    }
}

impl View for App {
    fn view(&mut self, ui: &mut Ui) {
        self.hear();
        if self.core.link().take_devices_changed() {
            self.read_devices();
        }
        self.travel(ui);
        ui.boxed(Style::row().align(Align::Stretch).fill(), |ui| {
            self.sidebar(ui);
            ui.boxed(Style::col().fill().min_w(0.0), |ui| {
                Self::title_strip(ui);
                self.content(ui);
            });
        });
        self.start_dialog(ui);
        self.show_toast(ui);
        if self.go.is_some() {
            ui.refresh();
        }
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
        match self.wish.take() {
            Some(Wish::Show) => win.show(),
            Some(Wish::Quit) => win.quit(),
            None if !win.visible() => window::give_back_memory(),
            None => {}
        }
    }

    /// Closing hides the window; the app goes on in the notification area.
    fn closing(&mut self, win: &mut Control<'_>) {
        self.toast = None;
        win.hide();
    }

    fn tray_clicked(&mut self, win: &mut Control<'_>) {
        win.show();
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
            entry(SHOW, "Show"),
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
            SHOW => return win.show(),
            QUIT => return win.quit(),
            RELEASE => Box::new(|state| commands::release_all(state).map(|_| ())),
            _ => {
                let i = id.wrapping_sub(PROFILE) as usize;
                let Some(name) = self.profiles.names.get(i).cloned() else {
                    return;
                };
                Box::new(move |state| profile_menu::switch_to(state, &name))
            }
        };
        self.core.job(
            "cc-tray",
            move |core| run(&core.state),
            |app, done| {
                if let Err(err) = done {
                    tracing::warn!(%err, "a choice in the icon's menu failed");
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
