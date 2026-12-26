//! The mutex, the hidden window and the message between two instances.

use std::ffi::c_void;
use std::mem::size_of;
use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, SetLastError, WIN32_ERROR, WPARAM,
};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowW,
    GWLP_USERDATA, GetWindowLongPtrW, GetWindowThreadProcessId, RegisterClassExW, SMTO_NORMAL,
    SendMessageTimeoutW, SetWindowLongPtrW, WM_COPYDATA, WM_NCCREATE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR};

use super::OwnedHandle;
use crate::Error;

/// A named mutex that exists as long as the value.
#[derive(Debug)]
pub struct Mutex {
    _handle: OwnedHandle,
}

impl Mutex {
    /// Creates the mutex `name`; `None` when another process has it.
    pub fn claim(name: &str) -> Result<Option<Self>, Error> {
        // SAFETY: `name` lives through the call. The error is cleared first, so that ERROR_ALREADY_EXISTS can only
        // come from this call.
        let (handle, existed) = unsafe {
            SetLastError(WIN32_ERROR(0));
            let handle = CreateMutexW(None, false, &HSTRING::from(name))
                .map_err(|e| Error::win32("CreateMutexW", &e))?;
            (OwnedHandle(handle), GetLastError() == ERROR_ALREADY_EXISTS)
        };
        Ok((!existed).then_some(Self { _handle: handle }))
    }
}

/// Gets the kind and the bytes of every message.
pub type Heard = Box<dyn Fn(usize, &[u8])>;

/// A hidden window that hears [`send`].
pub struct Listener {
    window: HWND,
    /// The window has its address. Boxed twice to get a thin pointer.
    _heard: Box<Heard>,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listener")
            .field("window", &self.window)
            .finish_non_exhaustive()
    }
}

impl Listener {
    pub fn open(class: &str, name: &str, heard: Heard) -> Result<Self, Error> {
        let heard = Box::new(heard);
        let class = HSTRING::from(class);
        // SAFETY: the strings live through the calls. The window gets the address of `heard`, which lives in the
        // returned value; its drop destroys the window first. Registering a class twice only fails.
        let window = unsafe {
            let instance = GetModuleHandleW(None).map_err(|e| Error::win32("GetModuleHandleW", &e))?;
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..WNDCLASSEXW::default()
            });
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                &class,
                &HSTRING::from(name),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                Some((&raw const *heard).cast()),
            )
        }
        .map_err(|e| Error::win32("CreateWindowExW", &e))?;
        Ok(Self {
            window,
            _heard: heard,
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // SAFETY: the window was created by this thread (`Listener` is not `Send`) and nobody else destroys it.
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

unsafe extern "system" fn window_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            // SAFETY: with WM_NCCREATE `l` points to the CREATESTRUCTW of this window.
            unsafe {
                let create = &*(l.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            }
        }
        WM_COPYDATA => {
            // SAFETY: the window has the address of the `Heard` of its `Listener`, which outlives it. With
            // WM_COPYDATA `l` points to a COPYDATASTRUCT with `cbData` bytes that Windows keeps until this returns.
            unsafe {
                let heard = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Heard;
                let data = l.0 as *const COPYDATASTRUCT;
                if let (Some(heard), Some(data)) = (heard.as_ref(), data.as_ref()) {
                    let bytes = if data.lpData.is_null() {
                        &[][..]
                    } else {
                        std::slice::from_raw_parts(data.lpData.cast::<u8>(), data.cbData as usize)
                    };
                    heard(data.dwData, bytes);
                }
            }
            return LRESULT(1);
        }
        _ => {}
    }
    // SAFETY: called with the arguments Windows passed in.
    unsafe { DefWindowProcW(window, msg, w, l) }
}

/// Sends `bytes` to the window `class`/`name`, waiting up to one second for it to appear and ten for its answer.
pub fn send(class: &str, name: &str, kind: usize, bytes: &[u8]) -> bool {
    let (class, name) = (HSTRING::from(class), HSTRING::from(name));
    let find = || {
        // SAFETY: both strings live through the call.
        unsafe { FindWindowW(&class, &name) }.ok()
    };
    // An instance that is just starting has the mutex a moment before the window.
    let window = (0..40).find_map(|_| {
        find().or_else(|| {
            std::thread::sleep(Duration::from_millis(25));
            None
        })
    });
    let Some(window) = window else {
        tracing::warn!("another instance runs, but its window was not found");
        return false;
    };
    let data = COPYDATASTRUCT {
        dwData: kind,
        cbData: u32::try_from(bytes.len()).unwrap_or(0),
        lpData: bytes.as_ptr() as *mut c_void,
    };
    // SAFETY: `data` and `bytes` live until the call returns; the receiver only reads them.
    let sent = unsafe {
        // Only the process the user started may come to the front. It passes that right on.
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM((&raw const data) as isize),
            SMTO_NORMAL,
            10_000,
            None,
        )
    };
    if sent.0 == 0 {
        tracing::warn!("the running instance did not answer in time");
    }
    sent.0 != 0
}

/// Handles the messages waiting for this thread's windows.
#[cfg(test)]
pub fn handle_messages() {
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
    let mut msg = MSG::default();
    // SAFETY: `msg` is a local that lives through the calls.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&msg);
        }
    }
}
