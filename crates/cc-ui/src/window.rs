//! The window: Win32 messages in, pixels out.
//!
//! It is a panel next to the clock. There is one hidden top-level window for the whole life of the program; it owns the
//! icon in the notification area and hears about the end of the session. A click on the icon shows it in the corner of
//! the screen, a click elsewhere hides it again. It is as wide as the program says and as high as its page asks for.
//! Everything that is needed to draw (fonts, the description, the strip that is painted) exists only while the window
//! is on screen and goes when it is hidden. There is no picture of the whole window: Windows keeps one anyway, and what
//! it asks for again is painted again.
//!
//! Windows sends messages from inside its own functions. So nothing that can do that is called while the app is
//! borrowed: handlers leave an [`Action`] and [`Host::act`] carries it out afterwards.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWMWINDOWATTRIBUTE, DwmFlush, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, PAINTSTRUCT,
    ReleaseDC, SRCCOPY, ScreenToClient, SelectObject, UpdateWindow, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetSystemMetricsForDpi,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, HIMC, IACE_DEFAULT, ImmAssociateContextEx, ImmGetContext, ImmReleaseContext,
    ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, GetFocus, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_HOME, VK_LBUTTON, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RBUTTON, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DROPSHADOW, CS_OWNDC, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GCL_STYLE, GCLP_HICON, GCLP_HICONSM, GWLP_USERDATA, GetClassLongPtrW, GetClientRect, GetForegroundWindow,
    GetMessageTime, GetMessageW, GetWindowLongPtrW, HTCLIENT, ICON_BIG, IDC_ARROW, IDC_CROSS, IDC_HAND,
    IDC_IBEAM, IsWindowVisible, KillTimer, LoadCursorW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXDOUBLECLK, SM_CXICON, SM_CXSMICON,
    SPI_GETWHEELSCROLLLINES, SPI_SETWORKAREA, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOCOPYBITS,
    SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetClassLongPtrW, SetCoalescableTimer, SetCursor,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW,
    TranslateMessage, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ENDSESSION, WM_ERASEBKGND, WM_GETICON, WM_GETOBJECT,
    WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONUP, WNDCLASSEXW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::a11y::{Events, Reader};
use crate::canvas::Canvas;
use crate::clipboard;
use crate::geom::IRect;
use crate::scene::Scene;
use crate::spot::Spot;
use crate::style::Cursor;
use crate::text::Fonts;
use crate::tray::{MenuItem, NIN_KEYSELECT, NIN_SELECT, Tray};
use crate::ui::{Button, Command, Event, Key, Mods, Ui, View};

/// Something was sent with [`Waker::wake`].
const WM_WAKE: u32 = WM_APP + 1;
/// The notification area reports a click.
const WM_TRAY: u32 = WM_APP + 2;
/// The window has been shown: get ready for screen readers.
const WM_READY: u32 = WM_APP + 3;
/// A screen reader asked for something.
const WM_ACCESS: u32 = WM_APP + 4;
/// Another window was activated.
const WM_AWAY: u32 = WM_APP + 5;
/// The timer of what is on screen.
const TIMER: usize = 1;
/// The timer of [`App::tick`].
const TICK: usize = 2;
/// The timer that looks once more whether the user went on to another window.
const AWAY: usize = 3;
/// Dots per inch at 100 %.
const DPI: f32 = 96.0;
/// The thin line Windows draws around the window, as `0x00BBGGRR`.
const FRAME: u32 = 0x0033_3333;
/// A click on the icon takes the window's focus first, which hides the window. One that closed it so short ago is meant
/// to close it.
const JUST_NOW: Duration = Duration::from_millis(400);

/// A program with one window and an icon in the notification area.
pub trait App: View {
    /// [`Waker::wake`] was called.
    fn woken(&mut self, win: &mut Control<'_>);
    /// The window is to close, for example with Alt+F4.
    fn closing(&mut self, win: &mut Control<'_>);
    /// The user went on to another window.
    fn left(&mut self, win: &mut Control<'_>);
    /// The icon in the notification area was clicked; `open` says whether the window was shown at that moment.
    fn tray_clicked(&mut self, win: &mut Control<'_>, open: bool);
    /// What the menu of the icon shows now.
    fn tray_menu(&mut self) -> Vec<MenuItem>;
    /// An entry of that menu was chosen.
    fn tray_chosen(&mut self, win: &mut Control<'_>, id: u32);
    /// [`Options::every`] has passed again.
    fn tick(&mut self, win: &mut Control<'_>);
    /// News about the end of the user's session.
    fn session(&mut self, win: &mut Control<'_>, news: Session);
}

/// Whether the user's session ends (sign-out, shutdown), or an installer needs the program out of the way. The number
/// holds Windows' `ENDSESSION_*` flags, which tell these apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    /// Windows asks whether it may end. It always may.
    MayEnd(u32),
    /// It ends now. The process can be gone as soon as the handler returns.
    Ends(u32),
    /// It does not end after all.
    Stays(u32),
}

/// What the window looks like from outside.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Its title, also the tooltip of the icon in the notification area.
    pub title: &'static str,
    /// Name of its window class.
    pub class: &'static str,
    /// Its width in logical pixels.
    pub width: f32,
    /// Its greatest height in logical pixels. It gets less where the screen has less room.
    pub most: f32,
    /// Resource id of the icon.
    pub icon: u16,
    /// Called each time the icon was added, on a thread that may wait.
    pub icon_added: fn(),
    /// How often [`App::tick`] is called, also while the window is hidden. Windows may join it with other work.
    pub every: Duration,
}

/// What a handler asks of the window. It happens when the handler has returned.
#[derive(Debug)]
pub struct Control<'a> {
    todo: &'a mut VecDeque<Action>,
    visible: bool,
}

impl Control<'_> {
    /// Shows the window and brings it to the front.
    pub fn show(&mut self) {
        self.todo.push_back(Action::Show);
    }

    /// Hides the window and frees everything it needed.
    pub fn hide(&mut self) {
        self.todo.push_back(Action::Hide);
    }

    /// Ends [`run`].
    pub fn quit(&mut self) {
        self.todo.push_back(Action::Quit);
    }

    /// Whether the window is shown.
    pub fn visible(&self) -> bool {
        self.visible
    }
}

/// Wakes the window's thread from any other thread.
#[derive(Debug, Clone)]
pub struct Waker {
    hwnd: isize,
    sent: Arc<AtomicBool>,
}

impl Waker {
    /// [`App::woken`] will be called soon, once for any number of calls before it.
    pub fn wake(&self) {
        if !self.sent.swap(true, Ordering::AcqRel) {
            post(HWND(self.hwnd as *mut _), WM_WAKE);
        }
    }

    /// The window as a number, for Windows functions elsewhere.
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }
}

#[derive(Debug)]
enum Action {
    Show,
    Hide,
    Quit,
    /// Puts the window where it belongs, in the size the page asks for.
    Fit,
    Close,
    Copy(String),
    Capture(bool),
    TrayMenu(i32, i32),
    /// The menu of a text field at a point of the client area, and whether something is selected.
    EditMenu(i32, i32, bool),
    Raise(Events),
}

/// The pixels in which the window is painted, one strip after the other. They stay in the processor's cache.
struct Strip {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    px: *mut u32,
    w: i32,
}

impl Strip {
    /// Rows of a strip.
    const ROWS: i32 = 64;

    fn new(w: i32) -> Result<Self> {
        let w = w.max(1);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -Self::ROWS,
                biPlanes: 1,
                biBitCount: 32,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut px = std::ptr::null_mut();
        // SAFETY: `info` describes a 32-bit image; `px` receives the address of its pixels, which live as long as the
        // bitmap. Both objects are freed in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut px, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e);
                }
            };
            let before = SelectObject(dc, bitmap.into());
            Ok(Self {
                dc,
                bitmap,
                before,
                px: px.cast(),
                w,
            })
        }
    }

    /// Paints `part` of the scene to the window.
    fn paint(&mut self, to: HDC, scene: &Scene, fonts: &mut Fonts, part: IRect) {
        for top in (part.t..part.b).step_by(Self::ROWS as usize) {
            let r = IRect::new(part.l, top, part.r, part.b.min(top + Self::ROWS));
            // SAFETY: the bitmap has `w * ROWS` pixels of 32 bits and lives as long as `self`; Windows is done with
            // the last strip after `GdiFlush`. Both device contexts are alive.
            unsafe {
                let _ = GdiFlush();
                let px = std::slice::from_raw_parts_mut(self.px, (self.w * Self::ROWS) as usize);
                scene.paint(&mut Canvas::new(px, self.w as usize, r), fonts);
                let _ = BitBlt(to, r.l, r.t, r.w(), r.h(), Some(self.dc), 0, 0, SRCCOPY);
            }
        }
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        // SAFETY: the objects were created in `new` and nobody else has them.
        unsafe {
            SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Everything that exists only while the window is on screen.
struct Screen {
    ui: Ui,
    strip: Strip,
    /// What the window shows.
    scene: Scene,
    /// Size of the window in device pixels.
    size: (i32, i32),
    /// The size it was last asked to have.
    asked: (i32, i32),
    /// It is about to get that size and is painted then.
    fitting: bool,
}

struct State {
    hwnd: HWND,
    app: Box<dyn App>,
    options: Options,
    screen: Option<Screen>,
    reader: Option<Reader>,
    tray: Option<Tray>,
    sent: Arc<AtomicBool>,
    /// The corner of the screen the window belongs to.
    spot: Spot,
    /// Where the icon was clicked to open the window.
    icon: Option<(i32, i32)>,
    visible: bool,
    /// When it was shown last.
    opened: Option<Instant>,
    /// When the user went on to another window while it was shown.
    went: Option<Instant>,
    /// Whether it was shown when the mouse went down on the icon.
    was_open: Option<bool>,
    /// Windows will say when the pointer leaves.
    tracked: bool,
    /// The first half of a character that comes in two messages.
    half: u16,
    /// The last press: where, when, how often.
    clicks: (i32, i32, i32, u32),
    cursor: Cursor,
    timer: bool,
    /// The window has an input method; only while a text field has the focus.
    ime: bool,
    /// Windows draws no line around the window.
    framed: bool,
}

struct Host {
    state: RefCell<Option<State>>,
    todo: RefCell<VecDeque<Action>>,
    /// Sent to all windows when the taskbar was started again.
    taskbar_created: u32,
}

/// Runs a program: creates its window (hidden), then the app, and handles messages until [`Control::quit`].
///
/// `make` gets a [`Waker`] for other threads and can show the window right away.
pub fn run<A: App + 'static>(
    options: Options,
    make: impl FnOnce(Waker, &mut Control<'_>) -> A,
) -> Result<()> {
    // SAFETY: plain Win32 calls. `host` outlives the window: the window is destroyed before `run` returns, and its
    // procedure is the only user of the pointer it is given.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let dpi = GetDpiForSystem();
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = HSTRING::from(options.class);
        let icon = |metric| {
            let px = GetSystemMetricsForDpi(metric, dpi);
            crate::tray::load_icon(options.icon, px).unwrap_or_default()
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_OWNDC,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: icon(SM_CXICON),
            hIconSm: icon(SM_CXSMICON),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..WNDCLASSEXW::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let host = Host {
            state: RefCell::new(None),
            todo: RefCell::default(),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
        };
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            &class,
            &HSTRING::from(options.title),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            Some((&raw const host).cast()),
        )?;
        set_attribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, 1);
        // Windows 11 rounds the corners and draws the line and the shadow. Before that the page draws the line, and the
        // shadow is that of a menu.
        let round = set_attribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0 as u32)
            && set_attribute(hwnd, DWMWA_BORDER_COLOR, FRAME);
        if !round {
            SetClassLongPtrW(hwnd, GCL_STYLE, (CS_OWNDC | CS_DROPSHADOW).0 as isize);
        }
        set_ime(hwnd, false);
        let sent = Arc::new(AtomicBool::new(false));
        let waker = Waker {
            hwnd: hwnd.0 as isize,
            sent: sent.clone(),
        };
        let mut todo = VecDeque::new();
        let app = make(
            waker,
            &mut Control {
                todo: &mut todo,
                visible: false,
            },
        );
        *host.state.borrow_mut() = Some(State {
            hwnd,
            app: Box::new(app),
            options,
            screen: None,
            reader: None,
            tray: None,
            sent,
            spot: Spot::find(None),
            icon: None,
            visible: false,
            opened: None,
            went: None,
            was_open: None,
            framed: !round,
            tracked: false,
            half: 0,
            clicks: (0, 0, 0, 0),
            cursor: Cursor::Arrow,
            timer: false,
            ime: false,
        });
        host.todo.borrow_mut().append(&mut todo);
        // a minute more or less does not matter, so Windows need not wake the processor just for this
        let every = options.every.as_millis() as u32;
        SetCoalescableTimer(Some(hwnd), TICK, every, None, 60_000);
        host.act(hwnd);
        // after the window, because the taskbar takes its time to answer
        let tray = Tray::add(hwnd, WM_TRAY, options.icon, options.title, options.icon_added);
        host.with(|s| s.tray = Some(tray));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // the app goes first, while its window is still there
        drop(host.state.borrow_mut().take());
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

/// Shows an error in a plain message box; for failures before there is a window.
pub fn error_box(title: &str, text: &str) {
    // SAFETY: both strings live through the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(text),
            &HSTRING::from(title),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn post(hwnd: HWND, msg: u32) {
    // SAFETY: posting to a window that is gone only fails.
    let _ = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0)) };
}

/// Tells the compositor how to show the window. Returns whether this Windows knows that.
fn set_attribute(hwnd: HWND, which: DWMWINDOWATTRIBUTE, value: u32) -> bool {
    let size = size_of::<u32>() as u32;
    // SAFETY: `value` is a local that lives through the call.
    unsafe { DwmSetWindowAttribute(hwnd, which, (&raw const value).cast(), size).is_ok() }
}

/// Gives the window the user's input method or takes it away. Without a text field it is only in the way.
fn set_ime(hwnd: HWND, on: bool) {
    let how = if on { IACE_DEFAULT } else { 0 };
    // SAFETY: a plain call on the living window; no context of our own is passed.
    let _ = unsafe { ImmAssociateContextEx(hwnd, HIMC::default(), how) };
}

fn low(v: usize) -> i32 {
    i32::from(v as u16 as i16)
}

fn high(v: usize) -> i32 {
    i32::from((v >> 16) as u16 as i16)
}

fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: reads the state of this thread's keyboard.
    unsafe { GetKeyState(i32::from(key.0)) < 0 }
}

fn mods() -> Mods {
    Mods {
        shift: held(VK_SHIFT),
        ctrl: held(VK_CONTROL),
    }
}

fn key_of(vk: u16, ctrl: bool) -> Option<Key> {
    Some(match VIRTUAL_KEY(vk) {
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_ESCAPE => Key::Escape,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_APPS => Key::Menu,
        VIRTUAL_KEY(v @ 0x41..=0x5A) if ctrl => Key::Letter((v as u8).to_ascii_lowercase() as char),
        // the row above the letters and the keypad
        VIRTUAL_KEY(v @ (0x31..=0x39 | 0x61..=0x69)) if !ctrl => Key::Digit((v & 0xF) as u8),
        _ => return None,
    })
}

impl State {
    fn control<R>(
        &mut self,
        todo: &RefCell<VecDeque<Action>>,
        f: impl FnOnce(&mut dyn App, &mut Control<'_>) -> R,
    ) -> R {
        let mut todo = todo.borrow_mut();
        let mut control = Control {
            todo: &mut todo,
            visible: self.visible,
        };
        f(&mut *self.app, &mut control)
    }

    /// Gives an input to the interface and shows what changed.
    fn input(&mut self, todo: &RefCell<VecDeque<Action>>, event: Event) {
        let Some(s) = &mut self.screen else {
            return;
        };
        if s.ui.event(&mut *self.app, event) {
            self.present(todo);
        }
    }

    /// Shows what changed.
    fn present(&mut self, todo: &RefCell<VecDeque<Action>>) {
        let Some(s) = &mut self.screen else {
            return;
        };
        let scale = self.spot.scale;
        for c in s.ui.take_commands() {
            todo.borrow_mut().push_back(match c {
                Command::Close => Action::Close,
                Command::Copy(text) => Action::Copy(text),
                Command::EditMenu(x, y, selected) => {
                    Action::EditMenu((x * scale) as i32, (y * scale) as i32, selected)
                }
            });
        }
        if s.asked != s.ui.pixels() {
            // the window gets its new size first
            s.asked = s.ui.pixels();
            s.fitting = true;
            todo.borrow_mut().push_back(Action::Fit);
        } else if !s.fitting {
            s.paint(self.hwnd);
        }
        let typing = s.ui.is_typing();
        if typing != self.ime {
            self.ime = typing;
            set_ime(self.hwnd, typing);
        }
        if let Some(events) = self.reader.as_mut().and_then(|r| r.update(&s.ui)) {
            todo.borrow_mut().push_back(Action::Raise(events));
        }
        self.set_timer();
        self.set_cursor(false);
    }

    fn set_timer(&mut self) {
        let wake = self.screen.as_ref().and_then(|s| s.ui.next_wake());
        // SAFETY: the timer belongs to the living window.
        unsafe {
            if let Some(at) = wake {
                let ms = at.saturating_duration_since(Instant::now()).as_millis() as u32;
                SetTimer(Some(self.hwnd), TIMER, ms + 1, None);
                self.timer = true;
            } else if std::mem::take(&mut self.timer) {
                let _ = KillTimer(Some(self.hwnd), TIMER);
            }
        }
    }

    fn set_cursor(&mut self, always: bool) {
        let cursor = self.screen.as_ref().map(|s| s.ui.cursor()).unwrap_or_default();
        if always || (self.tracked && cursor != self.cursor) {
            self.cursor = cursor;
            let name = match cursor {
                Cursor::Arrow => IDC_ARROW,
                Cursor::Hand => IDC_HAND,
                Cursor::Text => IDC_IBEAM,
                Cursor::Cross => IDC_CROSS,
            };
            // SAFETY: loads a cursor Windows owns.
            unsafe { SetCursor(LoadCursorW(None, name).ok()) };
        }
    }

    /// How high the window may get where it stands, in logical pixels.
    fn room(&self) -> f32 {
        self.options.most.min(self.spot.room())
    }

    /// Creates everything that is needed to draw. [`Host::fit`] has to follow.
    fn prepare(&mut self) -> Result<()> {
        self.spot = Spot::find(self.icon);
        let (w, most) = (self.options.width, self.room());
        let mut ui = Ui::new(Fonts::new(self.spot.scale)?, w, most);
        ui.framed = self.framed;
        ui.resize(&mut *self.app, w, most);
        let asked = ui.pixels();
        self.screen = Some(Screen {
            ui,
            strip: Strip::new(asked.0)?,
            scene: Scene::default(),
            size: (0, 0),
            asked,
            fitting: true,
        });
        Ok(())
    }

    /// The screens, their scale or the taskbar changed: looks anew where the window belongs and how large it may get.
    fn settle(&mut self, todo: &RefCell<VecDeque<Action>>) {
        self.spot = Spot::find(self.icon);
        let (w, most) = (self.options.width, self.room());
        let Some(s) = &mut self.screen else {
            return;
        };
        if s.ui.scale() != self.spot.scale {
            s.ui.set_scale(self.spot.scale);
            // the same number of pixels is another size now
            s.size = (0, 0);
        }
        s.ui.resize(&mut *self.app, w, most);
        (s.asked, s.fitting) = (s.ui.pixels(), true);
        todo.borrow_mut().push_back(Action::Fit);
    }

    /// Paints everything if the window has another size than before.
    fn resized(&mut self) {
        let size = client_size(self.hwnd);
        let Some(s) = &mut self.screen else {
            return;
        };
        if size == s.size {
            return;
        }
        if size.0 != s.strip.w {
            match Strip::new(size.0) {
                Ok(new) => s.strip = new,
                Err(e) => {
                    tracing::error!(error = %e, "no memory for the window's pixels");
                    return;
                }
            }
        }
        s.size = size;
        s.paint(self.hwnd);
        // SAFETY: the window is alive. All of it was just painted, so Windows need not ask for the new parts.
        let _ = unsafe { ValidateRect(Some(self.hwnd), None) };
    }

    /// A point of the client area in logical pixels.
    fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.spot.scale, y as f32 / self.spot.scale)
    }

    fn track(&mut self) {
        if self.tracked {
            return;
        }
        let mut t = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: `t` is a local that lives through the call.
        self.tracked = unsafe { TrackMouseEvent(&mut t).is_ok() };
    }

    /// How many presses came at this place in a row.
    fn count_click(&mut self, x: i32, y: i32) -> u32 {
        // SAFETY: plain queries.
        let (now, within, near) = unsafe {
            (
                GetMessageTime(),
                GetDoubleClickTime() as i32,
                GetSystemMetricsForDpi(SM_CXDOUBLECLK, (self.spot.scale * DPI) as u32),
            )
        };
        let (cx, cy, at, n) = self.clicks;
        let again = now.wrapping_sub(at) <= within && (x - cx).abs() <= near && (y - cy).abs() <= near;
        let n = if again { n + 1 } else { 1 };
        self.clicks = (x, y, now, n);
        n
    }

    /// The user may have gone on to another window. A click on the icon right after the one that opened the window is the
    /// second half of a double click: whether it is one shows a moment later.
    fn went_away(&mut self, todo: &RefCell<VecDeque<Action>>) {
        // SAFETY: plain queries, and a timer of the living window.
        unsafe {
            if !self.visible || GetForegroundWindow() == self.hwnd {
                return;
            }
            let double = Duration::from_millis(GetDoubleClickTime().into());
            let open = self.opened.map_or(double, |t| t.elapsed());
            if let Some(rest) = double.checked_sub(open).filter(|r| !r.is_zero()) {
                SetTimer(Some(self.hwnd), AWAY, rest.as_millis() as u32 + 1, None);
                return;
            }
        }
        self.went = Some(Instant::now());
        self.control(todo, |app, win| app.left(win));
    }

    /// Whether the window is shown, or was until the click that is just being made.
    fn is_open(&self) -> bool {
        self.visible || self.went.is_some_and(|t| t.elapsed() < JUST_NOW)
    }
}

impl Screen {
    /// Paints what changed. A window that is not on screen is painted when Windows asks for it.
    fn paint(&mut self, hwnd: HWND) {
        let scene = self.ui.scene(self.size.0, self.size.1);
        // SAFETY: the window is alive; the context is released right after.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let changed = scene.changes(&self.scene);
                if !changed.is_empty() {
                    let dc = GetDC(Some(hwnd));
                    for r in changed {
                        self.strip.paint(dc, &scene, &mut self.ui.fonts, r);
                    }
                    ReleaseDC(Some(hwnd), dc);
                }
            }
        }
        self.scene = scene;
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: `r` is a local that lives through the call.
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    (r.right.max(1), r.bottom.max(1))
}

impl Host {
    /// Runs `f` on the state unless a handler further up is using it.
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> Option<R> {
        self.state.try_borrow_mut().ok()?.as_mut().map(f)
    }

    fn input(&self, event: Event) {
        self.with(|s| s.input(&self.todo, event));
    }

    fn paste(&self, hwnd: HWND) {
        if let Some(text) = clipboard::get(hwnd) {
            self.input(Event::Paste(text));
        }
    }

    /// Does what the handlers asked for.
    fn act(&self, hwnd: HWND) {
        loop {
            let next = self.todo.try_borrow_mut().ok().and_then(|mut t| t.pop_front());
            let Some(action) = next else {
                return;
            };
            // SAFETY: plain calls on the living window, made while nothing is borrowed.
            unsafe {
                match action {
                    Action::Show => self.show(hwnd),
                    Action::Hide => self.hide(hwnd),
                    Action::Quit => PostQuitMessage(0),
                    Action::Fit => self.fit(hwnd),
                    Action::Close => {
                        self.with(|s| s.control(&self.todo, |app, win| app.closing(win)));
                    }
                    Action::Copy(text) => {
                        if let Err(e) = clipboard::set(hwnd, &text) {
                            tracing::warn!(error = %e, "could not copy to the clipboard");
                        }
                    }
                    Action::Capture(true) => {
                        SetCapture(hwnd);
                    }
                    Action::Capture(false) => {
                        let _ = ReleaseCapture();
                    }
                    Action::TrayMenu(x, y) => {
                        let items = self.with(|s| s.app.tray_menu()).unwrap_or_default();
                        if let Some(id) = crate::tray::menu(hwnd, x, y, true, &items) {
                            self.with(|s| s.control(&self.todo, |app, win| app.tray_chosen(win, id)));
                        }
                    }
                    Action::EditMenu(x, y, selected) => {
                        let mut at = POINT { x, y };
                        let _ = ClientToScreen(hwnd, &mut at);
                        let entry = |id: u8, label: &str, enabled| MenuItem::Entry {
                            id: id.into(),
                            label: label.into(),
                            checked: false,
                            enabled,
                        };
                        let items = [
                            entry(b'x', "Cut", selected),
                            entry(b'c', "Copy", selected),
                            entry(b'v', "Paste", clipboard::has_text()),
                            MenuItem::Line,
                            entry(b'a', "Select all", true),
                        ];
                        let ctrl = Mods {
                            shift: false,
                            ctrl: true,
                        };
                        match crate::tray::menu(hwnd, at.x, at.y, false, &items) {
                            Some(id) if id == b'v'.into() => self.paste(hwnd),
                            Some(id) => self.input(Event::Key(Key::Letter(id as u8 as char), ctrl)),
                            None => {}
                        }
                    }
                    Action::Raise(events) => events.raise(),
                }
            }
        }
    }

    fn show(&self, hwnd: HWND) {
        let ready = self.with(|s| {
            if s.screen.is_none() {
                s.prepare()?;
            }
            (s.visible, s.went) = (true, None);
            Ok::<_, windows::core::Error>(())
        });
        if let Some(Err(e)) = ready {
            tracing::error!(error = %e, "could not prepare the window");
            return;
        }
        self.fit(hwnd);
        // SAFETY: plain calls on the living window, made while nothing is borrowed.
        unsafe {
            // first the picture, then the keyboard: getting the focus takes Windows longer than all the rest
            if !IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOWNA);
                let _ = UpdateWindow(hwnd);
                self.with(|s| s.opened = Some(Instant::now()));
            }
            let _ = SetForegroundWindow(hwnd);
        }
        post(hwnd, WM_READY);
    }

    fn hide(&self, hwnd: HWND) {
        let was = self.with(|s| {
            if let Some(screen) = &mut s.screen {
                screen.ui.finish(&mut *s.app);
            }
            (s.screen, s.reader) = (None, None);
            (s.icon, s.opened) = (None, None);
            (s.tracked, s.ime) = (false, false);
            s.set_timer();
            std::mem::take(&mut s.visible)
        });
        if was == Some(true) {
            set_ime(hwnd, false);
            // SAFETY: plain calls on the living window, made while nothing is borrowed.
            unsafe {
                let _ = KillTimer(Some(hwnd), AWAY);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            give_back_memory();
        }
    }

    /// Puts the window where it belongs, in the size the page asks for, and paints it.
    fn fit(&self, hwnd: HWND) {
        let place = self.with(|s| {
            let (w, h) = s.screen.as_ref()?.asked;
            let (x, y) = s.spot.place(w, h);
            Some((x, y, w, h))
        });
        let Some((x, y, w, h)) = place.flatten() else {
            return;
        };
        // SAFETY: plain calls on the living window, made while nothing is borrowed.
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                // right after the screen was refreshed there is enough time to paint before the next time
                let _ = DwmFlush();
            }
            let how = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
            let _ = SetWindowPos(hwnd, None, x, y, w, h, how);
        }
        self.with(|s| {
            // Windows sends no message when the size stays the same
            s.resized();
            if let Some(s) = &mut s.screen {
                s.fitting = false;
            }
            s.present(&self.todo);
        });
    }
}

/// Lets go of memory that is not needed while nothing is on screen: what the heaps keep for later, then the pages that
/// are in use but not used now. Windows takes both back otherwise too, but only when other programs run short.
pub fn give_back_memory() {
    /// `HEAP_OPTIMIZE_RESOURCES_INFORMATION`: the version and no flags.
    const ALL_CACHES: [u32; 2] = [1, 0];
    // SAFETY: no heap means every heap, for which the value is as above. Then the pseudo handle of this process; the
    // two values ask for exactly this.
    unsafe {
        let _ = HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some(ALL_CACHES.as_ptr().cast()),
            size_of_val(&ALL_CACHES),
        );
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Sends a pressed mouse button to the interface.
fn press(host: &Host, button: Button, x: i32, y: i32) {
    host.with(|s| {
        let n = s.count_click(x, y);
        let (px, py) = s.point(x, y);
        s.input(&host.todo, Event::Down(button, px, py, mods(), n));
    });
    host.todo.borrow_mut().push_back(Action::Capture(true));
}

fn release(host: &Host, button: Button, x: i32, y: i32) {
    host.todo.borrow_mut().push_back(Action::Capture(false));
    host.with(|s| {
        let (px, py) = s.point(x, y);
        s.input(&host.todo, Event::Up(button, px, py, mods()));
    });
}

fn pointer(host: &Host, x: i32, y: i32, down: bool) {
    let dragged = host.with(|s| {
        s.track();
        let (px, py) = s.point(x, y);
        // the button was let go where the window did not see it
        if !down && s.screen.as_ref().is_some_and(|s| s.ui.is_pressed()) {
            s.input(&host.todo, Event::Cancel);
        }
        s.input(&host.todo, Event::Move(px, py, mods()));
        s.screen.as_ref().is_some_and(|s| s.ui.is_pressed())
    });
    if dragged == Some(true) {
        // a drag is shown once per refresh of the screen, not once per report of the mouse
        // SAFETY: waits for the compositor.
        let _ = unsafe { DwmFlush() };
    }
}

fn to_client(hwnd: HWND, l: LPARAM) -> (i32, i32) {
    let mut p = POINT {
        x: low(l.0 as usize),
        y: high(l.0 as usize),
    };
    // SAFETY: `p` is a local that lives through the call.
    let _ = unsafe { ScreenToClient(hwnd, &mut p) };
    (p.x, p.y)
}

fn key_down(host: &Host, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
    let vk = w.0 as u16;
    let again = l.0 & (1 << 30) != 0;
    let mut m = mods();
    let alt = held(VK_MENU);
    // AltGr is Ctrl+Alt and types characters
    m.ctrl &= !alt;
    let key = match VIRTUAL_KEY(vk) {
        VK_F10 if m.shift => Some(Key::Menu),
        VK_LEFT if alt => Some(Key::Back),
        VK_RIGHT if alt => Some(Key::Forward),
        VK_BROWSER_BACK => Some(Key::Back),
        VK_BROWSER_FORWARD => Some(Key::Forward),
        _ if msg == WM_SYSKEYDOWN => None,
        _ => key_of(vk, m.ctrl),
    };
    match key {
        // a key that is held down moves and deletes again and again, but it chooses only once
        Some(Key::Enter | Key::Space | Key::Menu) if again => {}
        Some(Key::Letter('v')) => host.paste(hwnd),
        Some(k) => host.input(Event::Key(k, m)),
        None => return false,
    }
    true
}

/// Moves the window of an input method to the caret.
fn place_ime(host: &Host, hwnd: HWND) {
    let at = host.with(|s| {
        let c = s.screen.as_ref()?.ui.caret()?;
        Some(((c.x * s.spot.scale) as i32, (c.y * s.spot.scale) as i32))
    });
    let Some((x, y)) = at.flatten() else {
        return;
    };
    let form = COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: POINT { x, y },
        rcArea: RECT::default(),
    };
    // SAFETY: the context is released right after; `form` is a local.
    unsafe {
        let ctx = ImmGetContext(hwnd);
        let _ = ImmSetCompositionWindow(ctx, &form);
        let _ = ImmReleaseContext(hwnd, ctx);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: `WM_NCCREATE` carries the pointer given to `CreateWindowExW`: the `Host` in `run`, which outlives the
    // window. Before that message the slot is null. Everything else here passes on what Windows gave.
    unsafe {
        if msg == WM_NCCREATE {
            let create = &*(l.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let host = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Host).as_ref();
        let handled = host.and_then(|host| {
            let out = message(host, hwnd, msg, w, l);
            host.act(hwnd);
            out
        });
        handled.unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
    }
}

/// Handles a message; `None` leaves it to Windows.
fn message(host: &Host, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let done = Some(LRESULT(0));
    let (lx, ly) = (low(l.0 as usize), high(l.0 as usize));
    match msg {
        // ---- the window
        WM_ACTIVATE => {
            // hidden only when Windows is done with it: the other window may not be there yet
            if low(w.0) as u32 == WA_INACTIVE {
                post(hwnd, WM_AWAY);
            }
            None
        }
        WM_AWAY => {
            host.with(|s| s.went_away(&host.todo));
            done
        }
        WM_DPICHANGED => {
            // moving the window to its place brings this too, with the scale it already has
            host.with(|s| {
                if (w.0 & 0xFFFF) as f32 / DPI != s.spot.scale {
                    s.settle(&host.todo);
                }
            });
            done
        }
        WM_DISPLAYCHANGE => {
            host.with(|s| s.settle(&host.todo));
            None
        }
        WM_SIZE => {
            host.with(State::resized);
            done
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        // Programs that list windows ask for this again and again, and up to three times without an answer.
        WM_GETICON => {
            let big = w.0 as u32 == ICON_BIG;
            // SAFETY: a plain query.
            let icon = unsafe { GetClassLongPtrW(hwnd, if big { GCLP_HICON } else { GCLP_HICONSM }) };
            Some(LRESULT(icon as isize))
        }
        WM_PAINT => {
            host.with(State::resized);
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: `ps` is a local; `EndPaint` follows in every case.
            unsafe {
                let dc = BeginPaint(hwnd, &mut ps);
                host.with(|s| {
                    if let Some(s) = &mut s.screen {
                        let r = ps.rcPaint;
                        let r = IRect::new(r.left, r.top, r.right, r.bottom);
                        s.strip.paint(dc, &s.scene, &mut s.ui.fonts, r);
                    } else {
                        // another program made the hidden window visible
                        host.todo.borrow_mut().push_back(Action::Show);
                    }
                });
                let _ = EndPaint(hwnd, &ps);
            }
            done
        }
        // ---- mouse
        WM_MOUSEMOVE => {
            // a right button that is held has not been let go either
            pointer(host, lx, ly, held(VK_LBUTTON) || held(VK_RBUTTON));
            done
        }
        WM_MOUSELEAVE => {
            host.with(|s| s.tracked = false);
            host.input(Event::Leave);
            done
        }
        WM_LBUTTONDOWN => {
            press(host, Button::Left, lx, ly);
            done
        }
        WM_LBUTTONUP => {
            release(host, Button::Left, lx, ly);
            done
        }
        WM_RBUTTONDOWN => {
            press(host, Button::Right, lx, ly);
            done
        }
        WM_RBUTTONUP => {
            release(host, Button::Right, lx, ly);
            done
        }
        WM_XBUTTONUP => {
            let key = if high(w.0) == 1 { Key::Back } else { Key::Forward };
            host.input(Event::Key(key, Mods::default()));
            Some(LRESULT(1))
        }
        WM_CAPTURECHANGED => {
            host.input(Event::Cancel);
            done
        }
        WM_MOUSEWHEEL => {
            let (x, y) = to_client(hwnd, l);
            let mut lines = 3u32;
            // SAFETY: `lines` is a local that lives through the call.
            let _ = unsafe {
                SystemParametersInfoW(
                    SPI_GETWHEELSCROLLLINES,
                    0,
                    Some((&raw mut lines).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                )
            };
            // "one page" is a very large number
            let notches = high(w.0) as f32 / 120.0 * lines.min(18) as f32 / 3.0;
            host.with(|s| {
                let (px, py) = s.point(x, y);
                s.input(&host.todo, Event::Wheel(px, py, notches));
            });
            done
        }
        WM_SETCURSOR if low(l.0 as usize) as u32 == HTCLIENT => {
            host.with(|s| s.set_cursor(true));
            Some(LRESULT(1))
        }
        // ---- keyboard
        WM_KEYDOWN | WM_SYSKEYDOWN => key_down(host, hwnd, msg, w, l).then_some(LRESULT(0)),
        WM_CHAR => {
            // characters outside the first 65536 come in two halves
            let unit = w.0 as u16;
            host.with(|s| {
                let first = std::mem::replace(&mut s.half, unit);
                let second_half = (0xDC00..0xE000).contains(&unit);
                let units = [first, unit].into_iter().skip(usize::from(!second_half));
                for c in char::decode_utf16(units).flatten() {
                    s.input(&host.todo, Event::Char(c));
                }
            });
            done
        }
        WM_IME_STARTCOMPOSITION => {
            place_ime(host, hwnd);
            None
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            let on = msg == WM_SETFOCUS;
            host.with(|s| {
                if let Some(events) = s.reader.as_mut().and_then(|r| r.focus(on)) {
                    host.todo.borrow_mut().push_back(Action::Raise(events));
                }
            });
            host.input(Event::Active(on));
            done
        }
        // ---- the rest
        WM_TIMER if w.0 == TIMER => {
            host.input(Event::Refresh);
            done
        }
        WM_TIMER if w.0 == TICK => {
            host.with(|s| s.control(&host.todo, |app, win| app.tick(win)));
            done
        }
        WM_TIMER if w.0 == AWAY => {
            // SAFETY: the timer belongs to the living window.
            let _ = unsafe { KillTimer(Some(hwnd), AWAY) };
            host.with(|s| s.went_away(&host.todo));
            done
        }
        WM_QUERYENDSESSION | WM_ENDSESSION => {
            let flags = l.0 as u32;
            let news = match msg {
                WM_QUERYENDSESSION => Session::MayEnd(flags),
                _ if w.0 != 0 => Session::Ends(flags),
                _ => Session::Stays(flags),
            };
            host.with(|s| s.control(&host.todo, |app, win| app.session(win, news)));
            Some(LRESULT(isize::from(msg == WM_QUERYENDSESSION)))
        }
        WM_SETTINGCHANGE => {
            if w.0 as u32 == SPI_SETWORKAREA.0 {
                host.with(|s| s.settle(&host.todo));
            }
            host.input(Event::Refresh);
            None
        }
        WM_CLOSE => {
            host.with(|s| s.control(&host.todo, |app, win| app.closing(win)));
            done
        }
        WM_DESTROY => {
            // SAFETY: from here on the procedure no longer uses the host.
            unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            done
        }
        WM_WAKE => {
            host.with(|s| {
                s.sent.store(false, Ordering::Release);
                s.control(&host.todo, |app, win| app.woken(win));
                s.input(&host.todo, Event::Refresh);
            });
            done
        }
        WM_TRAY => {
            match (l.0 as u32) & 0xFFFF {
                WM_LBUTTONDOWN => {
                    host.with(|s| s.was_open = Some(s.is_open()));
                }
                // who clicks twice wants it open
                WM_LBUTTONDBLCLK => {
                    host.with(|s| s.was_open = Some(false));
                }
                NIN_SELECT | NIN_KEYSELECT => {
                    host.with(|s| {
                        let open = s.was_open.take().unwrap_or_else(|| s.is_open());
                        s.icon = Some((low(w.0), high(w.0)));
                        s.control(&host.todo, |app, win| app.tray_clicked(win, open));
                    });
                }
                WM_CONTEXTMENU => host
                    .todo
                    .borrow_mut()
                    .push_back(Action::TrayMenu(low(w.0), high(w.0))),
                _ => {}
            }
            done
        }
        WM_READY => {
            host.with(|s| {
                if s.screen.is_some() && s.reader.is_none() {
                    // SAFETY: a plain query.
                    let focused = unsafe { GetFocus() } == hwnd;
                    let window = hwnd.0 as isize;
                    let wake = move || post(HWND(window as *mut _), WM_ACCESS);
                    s.reader = Some(Reader::new(hwnd, s.options.title, focused, wake));
                }
            });
            done
        }
        WM_ACCESS => {
            host.with(|s| {
                let asked = s.reader.as_ref().map(Reader::take).unwrap_or_default();
                for r in asked {
                    if let Some(s) = &mut s.screen {
                        s.ui.ask(r);
                    }
                    s.input(&host.todo, Event::Refresh);
                }
            });
            done
        }
        WM_GETOBJECT => {
            let (answer, events) = host
                .with(|s| Some(s.reader.as_mut()?.object(w, l, &s.screen.as_ref()?.ui)))
                .flatten()?;
            // turned into the reply only now, because that can bring the same message again
            let reply = answer.map(Into::into);
            if let Some(events) = events {
                host.todo.borrow_mut().push_back(Action::Raise(events));
            }
            reply
        }
        m if m == host.taskbar_created => {
            host.with(|s| {
                if let Some(t) = &s.tray {
                    t.again();
                }
            });
            None
        }
        _ => None,
    }
}
