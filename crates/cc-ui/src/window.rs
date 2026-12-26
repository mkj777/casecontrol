//! The window: Win32 messages in, pixels out.
//!
//! There is one hidden top-level window for the whole life of the program. It owns the icon in the notification area
//! and hears about the end of the session. Everything that is needed to draw (fonts, the description, the strip that
//! is painted) exists only while the window is on screen and goes when it is hidden. There is no picture of the whole
//! window: Windows keeps one anyway, and what it asks for again is painted again.
//!
//! The frame is Windows' own (shadow, round corners, resizing, snapping); only the title bar is part of the page.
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
    DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE, DwmFlush,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, ClientToScreen, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint, GdiFlush, GetDC, GetMonitorInfoW, HBITMAP, HDC,
    HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT, ReleaseDC, SRCCOPY,
    ScreenToClient, SelectObject, UpdateWindow, ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, HIMC, IACE_DEFAULT, ImmAssociateContextEx, ImmGetContext, ImmReleaseContext,
    ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, GetFocus, GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT,
    TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_BROWSER_BACK, VK_BROWSER_FORWARD,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F10, VK_HOME, VK_LBUTTON, VK_LEFT, VK_MENU,
    VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_OWNDC, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GCLP_HICON, GCLP_HICONSM, GWLP_USERDATA, GetClassLongPtrW, GetClientRect, GetMessageTime, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCAPTION, HTCLIENT, HTLEFT,
    HTMAXBUTTON, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, ICON_BIG, IDC_ARROW, IDC_CROSS, IDC_HAND, IDC_IBEAM,
    IsIconic, IsWindowVisible, IsZoomed, KillTimer, LoadCursorW, MB_ICONERROR, MB_OK, MINMAXINFO, MSG,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SIZE_MINIMIZED,
    SM_CXDOUBLECLK, SM_CXICON, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CXSMICON, SM_CYSIZEFRAME,
    SPI_GETWHEELSCROLLLINES, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNA, SWP_NOACTIVATE,
    SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCoalescableTimer, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, WM_APP,
    WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION,
    WM_ERASEBKGND, WM_GETICON, WM_GETMINMAXINFO, WM_GETOBJECT, WM_IME_STARTCOMPOSITION, WM_KEYDOWN,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE,
    WM_NCCREATE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE,
    WM_NCMOUSEMOVE, WM_PAINT, WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFOCUS,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WM_XBUTTONUP, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR, Result, w};

use crate::a11y::{Events, Reader};
use crate::canvas::Canvas;
use crate::clipboard;
use crate::geom::IRect;
use crate::scene::Scene;
use crate::style::Cursor;
use crate::text::Fonts;
use crate::tray::{MenuItem, NIN_KEYSELECT, NIN_SELECT, Tray};
use crate::ui::{Button, Command, Event, Key, Mods, Region, Ui, View};

/// Something was sent with [`Waker::wake`].
const WM_WAKE: u32 = WM_APP + 1;
/// The notification area reports a click.
const WM_TRAY: u32 = WM_APP + 2;
/// The window has been shown: get ready for screen readers.
const WM_READY: u32 = WM_APP + 3;
/// A screen reader asked for something.
const WM_ACCESS: u32 = WM_APP + 4;
/// The timer of what is on screen.
const TIMER: usize = 1;
/// The timer of [`App::tick`].
const TICK: usize = 2;
/// Dots per inch at 100 %.
const DPI: f32 = 96.0;

/// A program with one window and an icon in the notification area.
pub trait App: View {
    /// [`Waker::wake`] was called.
    fn woken(&mut self, win: &mut Control<'_>);
    /// The window is to close: its button, Alt+F4 or the taskbar.
    fn closing(&mut self, win: &mut Control<'_>);
    /// The icon in the notification area was clicked.
    fn tray_clicked(&mut self, win: &mut Control<'_>);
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
    /// Size of the content in logical pixels.
    pub size: (f32, f32),
    /// Smallest size of the content.
    pub min: (f32, f32),
    /// Resource id of the icon.
    pub icon: u16,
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

    /// Whether the window is shown (it may be minimized).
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
    Minimize,
    ToggleMaximize,
    Close,
    Copy(String),
    Capture(bool),
    Move(RECT),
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
        // some room, so that not every step of a resize needs a new one
        let w = (w.max(1) + 255) & !255;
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
    /// Size of the content in device pixels.
    size: (i32, i32),
}

struct State {
    hwnd: HWND,
    app: Box<dyn App>,
    options: Options,
    screen: Option<Screen>,
    reader: Option<Reader>,
    tray: Option<Tray>,
    sent: Arc<AtomicBool>,
    scale: f32,
    visible: bool,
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
        let (w, h) = window_size(options.size, dpi);
        let hwnd = CreateWindowExW(
            Default::default(),
            &class,
            &HSTRING::from(options.title),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            w,
            h,
            None,
            None,
            Some(instance),
            Some((&raw const host).cast()),
        )?;
        set_flag(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, true);
        set_ime(hwnd, false);
        fit_window(hwnd, options.size);
        let scale = GetDpiForWindow(hwnd) as f32 / DPI;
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
            scale,
            visible: false,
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
        let tray = Tray::add(hwnd, WM_TRAY, options.icon, options.title);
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

/// Turns on or off something the compositor does with the window.
fn set_flag(hwnd: HWND, flag: DWMWINDOWATTRIBUTE, on: bool) {
    let on = i32::from(on);
    // SAFETY: `on` is a local that lives through the call.
    let _ = unsafe { DwmSetWindowAttribute(hwnd, flag, (&raw const on).cast(), size_of::<i32>() as u32) };
}

/// Gives the window the user's input method or takes it away. Without a text field it is only in the way.
fn set_ime(hwnd: HWND, on: bool) {
    let how = if on { IACE_DEFAULT } else { 0 };
    // SAFETY: a plain call on the living window; no context of our own is passed.
    let _ = unsafe { ImmAssociateContextEx(hwnd, HIMC::default(), how) };
}

/// Width of the invisible resize border.
fn frame(dpi: u32) -> (i32, i32) {
    // SAFETY: plain queries.
    unsafe {
        let pad = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        (
            GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + pad,
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + pad,
        )
    }
}

/// The screen the window is on.
fn monitor_of(hwnd: HWND) -> MONITORINFO {
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: `monitor` is a local that lives through the call.
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut monitor);
    }
    monitor
}

/// Size of a window with a content of `size`, in device pixels.
fn window_size(size: (f32, f32), dpi: u32) -> (i32, i32) {
    let (fx, fy) = frame(dpi);
    let px = |v: f32| (v * dpi as f32 / DPI).round() as i32;
    (px(size.0) + 2 * fx, px(size.1) + fy)
}

/// Makes the new window fit the screen Windows put it on: another scale than the main screen's, or too little room.
fn fit_window(hwnd: HWND, size: (f32, f32)) {
    let area = monitor_of(hwnd).rcWork;
    let mut now = RECT::default();
    // SAFETY: `now` is a local that lives through the call.
    unsafe {
        let _ = GetWindowRect(hwnd, &mut now);
        let (w, h) = window_size(size, GetDpiForWindow(hwnd));
        let (w, h) = (w.min(area.right - area.left), h.min(area.bottom - area.top));
        let x = now.left.min(area.right - w).max(area.left);
        let y = now.top.min(area.bottom - h).max(area.top);
        let fits = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        if fits != now {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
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
        for c in s.ui.take_commands() {
            todo.borrow_mut().push_back(match c {
                Command::Minimize => Action::Minimize,
                Command::ToggleMaximize => Action::ToggleMaximize,
                Command::Close => Action::Close,
                Command::Copy(text) => Action::Copy(text),
                Command::EditMenu(x, y, selected) => {
                    Action::EditMenu((x * self.scale) as i32, (y * self.scale) as i32, selected)
                }
            });
        }
        let scene = s.ui.scene(s.size.0, s.size.1);
        // SAFETY: the window is alive; the context is released right after. A window that is not on screen is painted
        // when Windows asks for it.
        unsafe {
            if IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() {
                let changed = scene.changes(&s.scene);
                if !changed.is_empty() {
                    let dc = GetDC(Some(self.hwnd));
                    for r in changed {
                        s.strip.paint(dc, &scene, &mut s.ui.fonts, r);
                    }
                    ReleaseDC(Some(self.hwnd), dc);
                }
            }
        }
        s.scene = scene;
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

    /// Creates everything that is needed to draw, and draws.
    fn prepare(&mut self, todo: &RefCell<VecDeque<Action>>) -> Result<()> {
        if self.screen.is_some() {
            return Ok(());
        }
        let size = client_size(self.hwnd);
        let (w, h) = (size.0 as f32 / self.scale, size.1 as f32 / self.scale);
        let mut ui = Ui::new(Fonts::new(self.scale)?, w, h);
        ui.resize(&mut *self.app, w, h);
        self.screen = Some(Screen {
            ui,
            strip: Strip::new(size.0)?,
            scene: Scene::default(),
            size,
        });
        self.present(todo);
        Ok(())
    }

    fn resized(&mut self, todo: &RefCell<VecDeque<Action>>) {
        let size = client_size(self.hwnd);
        // SAFETY: a plain query.
        let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        let Some(s) = &mut self.screen else {
            return;
        };
        if size == s.size && maximized == s.ui.maximized {
            return;
        }
        if size.0 > s.strip.w || size.0 + 512 < s.strip.w {
            match Strip::new(size.0) {
                Ok(new) => s.strip = new,
                Err(e) => {
                    tracing::error!(error = %e, "no memory for the window's pixels");
                    return;
                }
            }
        }
        s.size = size;
        s.ui.maximized = maximized;
        s.ui.resize(
            &mut *self.app,
            size.0 as f32 / self.scale,
            size.1 as f32 / self.scale,
        );
        self.present(todo);
        // SAFETY: the window is alive. All of it was just painted, so Windows need not ask for the new parts.
        let _ = unsafe { ValidateRect(Some(self.hwnd), None) };
    }

    fn rescale(&mut self, scale: f32) {
        self.scale = scale;
        if let Some(s) = &mut self.screen {
            s.ui.set_scale(scale);
            // the same number of pixels is another size now
            s.size = (0, 0);
        }
    }

    /// A point of the client area in logical pixels.
    fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    fn track(&mut self, outside: bool) {
        if self.tracked {
            return;
        }
        let mut t = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: if outside {
                TME_LEAVE | TME_NONCLIENT
            } else {
                TME_LEAVE
            },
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
                GetSystemMetricsForDpi(SM_CXDOUBLECLK, (self.scale * DPI) as u32),
            )
        };
        let (cx, cy, at, n) = self.clicks;
        let again = now.wrapping_sub(at) <= within && (x - cx).abs() <= near && (y - cy).abs() <= near;
        let n = if again { n + 1 } else { 1 };
        self.clicks = (x, y, now, n);
        n
    }

    /// Which part of the window a point (in client pixels) is.
    fn hit_test(&self, x: i32, y: i32) -> u32 {
        // SAFETY: a plain query.
        let (fx, fy) = frame(unsafe { GetDpiForWindow(self.hwnd) });
        // SAFETY: a plain query.
        let maximized = unsafe { IsZoomed(self.hwnd).as_bool() };
        let (px, py) = self.point(x, y);
        let region = self.screen.as_ref().map_or(Region::Page, |s| s.ui.region(px, py));
        // the upper edge has no frame of its own; over the window's buttons it is thinner
        let edge = if region == Region::Caption { fy } else { fy / 2 };
        if !maximized && y < edge {
            let w = client_size(self.hwnd).0;
            return match () {
                () if x < fx => HTTOPLEFT,
                () if x >= w - fx => HTTOPRIGHT,
                () => HTTOP,
            };
        }
        match region {
            Region::Page => HTCLIENT,
            Region::Caption => HTCAPTION,
            Region::Maximize => HTMAXBUTTON,
        }
    }
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut r = RECT::default();
    // SAFETY: `r` is a local that lives through the call.
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    (r.right.max(1), r.bottom.max(1))
}

/// A maximized window covers the whole screen; where the taskbar hides itself, it leaves a line free to call it.
fn keep_taskbar_edge(hwnd: HWND, r: &mut RECT) {
    let screen = monitor_of(hwnd).rcMonitor;
    for (edge, side) in [(ABE_LEFT, 0), (ABE_TOP, 1), (ABE_RIGHT, 2), (ABE_BOTTOM, 3)] {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            uEdge: edge,
            rc: screen,
            ..APPBARDATA::default()
        };
        // SAFETY: `data` is a local that lives through the call.
        if unsafe { SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) } != 0 {
            match side {
                0 => r.left += 2,
                1 => r.top += 2,
                2 => r.right -= 2,
                _ => r.bottom -= 2,
            }
        }
    }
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
                    Action::Hide => {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        self.with(|s| {
                            s.visible = false;
                            s.screen = None;
                            s.reader = None;
                            s.tracked = false;
                            s.set_timer();
                        });
                        give_back_memory();
                    }
                    Action::Quit => PostQuitMessage(0),
                    Action::Minimize => {
                        let _ = ShowWindow(hwnd, SW_MINIMIZE);
                    }
                    Action::ToggleMaximize => {
                        let to = if IsZoomed(hwnd).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        };
                        let _ = ShowWindow(hwnd, to);
                    }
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
                    Action::Move(r) => {
                        let (w, h) = (r.right - r.left, r.bottom - r.top);
                        let _ = SetWindowPos(hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                        // Windows sends no message when the size stays the same
                        self.with(|s| s.resized(&self.todo));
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
            s.visible = true;
            s.prepare(&self.todo)
        });
        if let Some(Err(e)) = ready {
            tracing::error!(error = %e, "could not prepare the window");
            return;
        }
        // SAFETY: plain calls on the living window, made while nothing is borrowed.
        unsafe {
            // First the picture, then the keyboard: getting the focus takes Windows longer than all the rest. It would
            // also blend the window in slowly.
            if !IsWindowVisible(hwnd).as_bool() {
                set_flag(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, true);
                let _ = ShowWindow(hwnd, SW_SHOWNA);
                let _ = UpdateWindow(hwnd);
                set_flag(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, false);
            }
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        post(hwnd, WM_READY);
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
fn press(host: &Host, button: Button, x: i32, y: i32, capture: bool) {
    host.with(|s| {
        let n = s.count_click(x, y);
        let (px, py) = s.point(x, y);
        s.input(&host.todo, Event::Down(button, px, py, mods(), n));
    });
    if capture {
        host.todo.borrow_mut().push_back(Action::Capture(true));
    }
}

fn release(host: &Host, button: Button, x: i32, y: i32) {
    host.todo.borrow_mut().push_back(Action::Capture(false));
    host.with(|s| {
        let (px, py) = s.point(x, y);
        s.input(&host.todo, Event::Up(button, px, py, mods()));
    });
}

fn pointer(host: &Host, x: i32, y: i32, down: bool, outside: bool) {
    let dragged = host.with(|s| {
        s.track(outside);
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
        Some(((c.x * s.scale) as i32, (c.y * s.scale) as i32))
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
        // ---- frame
        WM_NCCALCSIZE => {
            // SAFETY: Windows passes a rectangle to be changed in place, alone or as the first of its parameters.
            // `DefWindowProcW` takes off the frame on all sides; the upper side is given back, so the title bar is
            // part of the page.
            unsafe {
                let r = l.0 as *mut RECT;
                let top = (*r).top;
                DefWindowProcW(hwnd, msg, w, l);
                let r = &mut *r;
                r.top = top;
                if IsZoomed(hwnd).as_bool() {
                    r.top += frame(GetDpiForWindow(hwnd)).1;
                    keep_taskbar_edge(hwnd, r);
                }
            }
            done
        }
        // no old frame flashes up around the content
        // SAFETY: the same message with the value that means "do not draw".
        WM_NCACTIVATE => Some(unsafe { DefWindowProcW(hwnd, msg, w, LPARAM(-1)) }),
        WM_NCHITTEST => {
            // SAFETY: passes the message on.
            let by_frame = unsafe { DefWindowProcW(hwnd, msg, w, l) };
            let side = [HTLEFT, HTRIGHT, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT];
            if side.contains(&(by_frame.0 as u32)) {
                return Some(by_frame);
            }
            let (x, y) = to_client(hwnd, l);
            host.with(|s| LRESULT(s.hit_test(x, y) as isize))
        }
        WM_GETMINMAXINFO => {
            host.with(|s| {
                // SAFETY: a plain query.
                let (fx, fy) = frame(unsafe { GetDpiForWindow(hwnd) });
                // SAFETY: Windows passes this structure to be changed in place.
                let info = unsafe { &mut *(l.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT {
                    x: (s.options.min.0 * s.scale) as i32 + 2 * fx,
                    y: (s.options.min.1 * s.scale) as i32 + fy,
                };
            });
            done
        }
        WM_DPICHANGED => {
            host.with(|s| s.rescale((w.0 & 0xFFFF) as f32 / DPI));
            // SAFETY: Windows passes the place it suggests.
            let r = unsafe { *(l.0 as *const RECT) };
            host.todo.borrow_mut().push_back(Action::Move(r));
            done
        }
        WM_SIZE => {
            if w.0 as u32 != SIZE_MINIMIZED {
                host.with(|s| s.resized(&host.todo));
            }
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
            host.with(|s| s.resized(&host.todo));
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
            pointer(host, lx, ly, held(VK_LBUTTON), false);
            done
        }
        WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
            host.with(|s| s.tracked = false);
            host.input(Event::Leave);
            done
        }
        WM_LBUTTONDOWN => {
            press(host, Button::Left, lx, ly, true);
            done
        }
        WM_LBUTTONUP => {
            release(host, Button::Left, lx, ly);
            done
        }
        WM_RBUTTONDOWN => {
            press(host, Button::Right, lx, ly, true);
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
        // The maximize button belongs to Windows, so that it can show its window layouts; the page still draws it.
        WM_NCMOUSEMOVE => {
            if w.0 as u32 == HTMAXBUTTON {
                let (x, y) = to_client(hwnd, l);
                pointer(host, x, y, held(VK_LBUTTON), true);
            } else {
                host.input(Event::Leave);
            }
            None
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w.0 as u32 == HTMAXBUTTON => {
            let (x, y) = to_client(hwnd, l);
            press(host, Button::Left, x, y, false);
            done
        }
        WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => {
            let (x, y) = to_client(hwnd, l);
            release(host, Button::Left, x, y);
            done
        }
        WM_NCLBUTTONDOWN => {
            // a press on the title bar closes menus, like a press anywhere else
            let (x, y) = to_client(hwnd, l);
            host.with(|s| {
                let (px, py) = s.point(x, y);
                s.input(&host.todo, Event::Down(Button::Left, px, py, Mods::default(), 1));
                s.input(&host.todo, Event::Cancel);
            });
            None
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
                NIN_SELECT | NIN_KEYSELECT => {
                    host.with(|s| s.control(&host.todo, |app, win| app.tray_clicked(win)));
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
