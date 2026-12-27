//! The icon in the notification area and its menu.
#![allow(unsafe_code)]

use std::mem::size_of;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetSystemMetrics, HICON, HMENU, IMAGE_ICON, LR_DEFAULTCOLOR,
    LoadImageW, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, PostMessageW, SM_CXSMICON,
    SM_MENUDROPALIGNMENT, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCSTR, PCWSTR, Result, w};

/// The icon was clicked, or Enter was pressed on it (`NIN_SELECT`, `NIN_KEYSELECT` in `shellapi.h`).
pub(crate) const NIN_SELECT: u32 = 0x400;
pub(crate) const NIN_KEYSELECT: u32 = 0x401;

/// The number of the icon. Windows remembers per program and number whether the user wants to see the icon next to the
/// clock; 2 is what the versions up to 0.1.4 used.
const ICON_ID: u32 = 2;

/// An entry in the menu of the icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// Something to choose.
    Entry {
        /// What [`crate::window::App::tray_chosen`] gets; not zero.
        id: u32,
        /// The text.
        label: String,
        /// Has a check mark.
        checked: bool,
        /// Can be chosen.
        enabled: bool,
    },
    /// A line between groups.
    Line,
    /// A menu in the menu.
    Menu {
        /// The text.
        label: String,
        /// Its entries.
        items: Vec<MenuItem>,
    },
}

/// The icon; it goes away with this value.
#[derive(Debug)]
pub(crate) struct Tray(Arc<Icon>);

#[derive(Debug)]
struct Icon {
    /// The window that hears the clicks, and the picture. Kept as numbers, because the icon is added by another thread.
    hwnd: isize,
    picture: isize,
    msg: u32,
    tip: &'static str,
    added: fn(),
    /// False once the icon is to be gone. Held while the taskbar is asked for something.
    wanted: Mutex<bool>,
}

/// Loads the program's icon in the size closest to `px`.
pub(crate) fn load_icon(id: u16, px: i32) -> Result<HICON> {
    // SAFETY: the resource belongs to this program and lives as long as it.
    unsafe {
        let module = GetModuleHandleW(None)?;
        let name = PCWSTR(id as usize as *const u16);
        let icon = LoadImageW(Some(module.into()), name, IMAGE_ICON, px, px, LR_DEFAULTCOLOR)?;
        Ok(HICON(icon.0))
    }
}

impl Tray {
    /// Shows the icon and calls `added` once it is there, on another thread. Clicks on it arrive as `msg`.
    pub(crate) fn add(hwnd: HWND, msg: u32, icon: u16, tip: &'static str, added: fn()) -> Self {
        // SAFETY: a plain query.
        let px = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) };
        let tray = Self(Arc::new(Icon {
            hwnd: hwnd.0 as isize,
            picture: load_icon(icon, px).unwrap_or_default().0 as isize,
            msg,
            tip,
            added,
            wanted: Mutex::new(true),
        }));
        tray.again();
        tray
    }

    /// Shows the icon, also again after the taskbar was started anew. A thread of its own does it: the taskbar can take
    /// long to answer, above all while Windows starts, and may not answer at all.
    pub(crate) fn again(&self) {
        let icon = self.0.clone();
        let add = move || {
            for pause in [0, 1, 2, 4, 8, 16] {
                std::thread::sleep(Duration::from_secs(pause));
                let wanted = icon.wanted.lock().unwrap_or_else(PoisonError::into_inner);
                if !*wanted {
                    return;
                }
                if icon.add() {
                    drop(wanted);
                    (icon.added)();
                    return;
                }
            }
            tracing::warn!("the icon could not be added to the notification area");
        };
        if let Err(err) = std::thread::Builder::new().name("cc-tray".into()).spawn(add) {
            tracing::warn!(%err, "the icon could not be added to the notification area");
        }
    }
}

impl Icon {
    fn data(&self) -> NOTIFYICONDATAW {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: HWND(self.hwnd as *mut _),
            uID: ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: self.msg,
            hIcon: HICON(self.picture as *mut _),
            Anonymous: NOTIFYICONDATAW_0 {
                uVersion: NOTIFYICON_VERSION_4,
            },
            ..NOTIFYICONDATAW::default()
        };
        let room = data.szTip.len() - 1;
        for (to, u) in data.szTip.iter_mut().zip(self.tip.encode_utf16().take(room)) {
            *to = u;
        }
        data
    }

    /// Asks the taskbar to show the icon. Whether it does; an icon it already has counts.
    fn add(&self) -> bool {
        let data = self.data();
        // SAFETY: `data` lives through the calls.
        unsafe {
            let there =
                Shell_NotifyIconW(NIM_ADD, &data).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &data).as_bool();
            there && Shell_NotifyIconW(NIM_SETVERSION, &data).as_bool()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        *self.0.wanted.lock().unwrap_or_else(PoisonError::into_inner) = false;
        // SAFETY: the data names the icon that was added.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.0.data()) };
    }
}

/// Lets menus follow Windows' dark mode. Windows has no public function for it; where these two are missing, menus
/// stay light.
fn allow_dark_menus() {
    type Unknown = unsafe extern "system" fn() -> isize;
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemes = unsafe extern "system" fn();
    const ALLOW_DARK: i32 = 1;
    // SAFETY: since Windows 10 1903 `uxtheme.dll` has these functions at the ordinals 135 and 136, with these types;
    // that is what Explorer uses. A missing one is `None`.
    unsafe {
        let Ok(lib) = LoadLibraryW(w!("uxtheme.dll")) else {
            return;
        };
        let at = |ordinal: usize| GetProcAddress(lib, PCSTR(ordinal as *const u8));
        if let (Some(set), Some(flush)) = (at(135), at(136)) {
            std::mem::transmute::<Unknown, SetPreferredAppMode>(set)(ALLOW_DARK);
            std::mem::transmute::<Unknown, FlushMenuThemes>(flush)();
        }
    }
}

fn fill(menu: HMENU, items: &[MenuItem]) -> Result<()> {
    // SAFETY: the menu is alive; the texts live through each call.
    unsafe {
        for item in items {
            match item {
                MenuItem::Entry {
                    id,
                    label,
                    checked,
                    enabled,
                } => {
                    let mut flags = MF_STRING;
                    if *checked {
                        flags |= MF_CHECKED;
                    }
                    if !enabled {
                        flags |= MF_GRAYED;
                    }
                    AppendMenuW(menu, flags, *id as usize, &escape(label))?;
                }
                MenuItem::Line => AppendMenuW(menu, MF_SEPARATOR, 0, None)?,
                MenuItem::Menu { label, items } => {
                    let sub = CreatePopupMenu()?;
                    AppendMenuW(menu, MF_POPUP | MF_STRING, sub.0 as usize, &escape(label))?;
                    fill(sub, items)?;
                }
            }
        }
    }
    Ok(())
}

/// In a menu `&` underlines the next letter; a doubled one is shown.
fn escape(label: &str) -> HSTRING {
    HSTRING::from(label.replace('&', "&&"))
}

/// Shows the menu at a point of the screen, above or below it, and waits until something is chosen.
pub(crate) fn menu(hwnd: HWND, x: i32, y: i32, above: bool, items: &[MenuItem]) -> Option<u32> {
    if items.is_empty() {
        return None;
    }
    allow_dark_menus();
    // SAFETY: the menu (and with it its submenus) is destroyed after use. The window has to be in the foreground, or
    // the menu would not close when the user clicks elsewhere; the empty message makes a second menu work.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        if let Err(e) = fill(menu, items) {
            tracing::warn!(error = %e, "could not build the menu");
        }
        let _ = SetForegroundWindow(hwnd);
        let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 {
            TPM_RIGHTALIGN
        } else {
            TPM_LEFTALIGN
        };
        let up = if above { TPM_BOTTOMALIGN } else { TPM_TOPALIGN };
        let flags = side | up | TPM_RIGHTBUTTON | TPM_NONOTIFY | TPM_RETURNCMD;
        let chosen = TrackPopupMenuEx(menu, flags.0, x, y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        u32::try_from(chosen.0).ok().filter(|id| *id != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ampersand_in_a_name_is_shown() {
        assert_eq!(escape("Work & play").to_string(), "Work && play");
    }
}
