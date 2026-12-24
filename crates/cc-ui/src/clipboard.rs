//! Text on the Windows clipboard.
#![allow(unsafe_code)]

use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::Result;

/// The clipboard while it is open. Only one program can have it at a time.
struct Open;

impl Open {
    fn new(hwnd: HWND) -> Result<Self> {
        let mut tries = 0;
        loop {
            // SAFETY: a plain call with the program's own window.
            match unsafe { OpenClipboard(Some(hwnd)) } {
                Ok(()) => return Ok(Self),
                // another program reads it right now
                Err(_) if tries < 5 => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => return Err(e),
            }
            tries += 1;
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened in `new`.
        let _ = unsafe { CloseClipboard() };
    }
}

/// Whether there is a text to paste.
pub(crate) fn has_text() -> bool {
    // SAFETY: a plain query.
    unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT.0)).is_ok() }
}

/// The text on the clipboard, if there is one.
pub(crate) fn get(hwnd: HWND) -> Option<String> {
    let _open = Open::new(hwnd).ok()?;
    // SAFETY: the handle belongs to the clipboard and stays valid while it is open; the lock gives the address of
    // `GlobalSize` bytes, read as UTF-16 up to the closing zero or the end.
    unsafe {
        let data = HGLOBAL(GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?.0);
        let at = GlobalLock(data).cast::<u16>();
        if at.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(at, GlobalSize(data) / 2);
        let len = all.iter().position(|u| *u == 0).unwrap_or(all.len());
        let text = String::from_utf16_lossy(&all[..len]);
        let _ = GlobalUnlock(data);
        Some(text)
    }
}

/// Replaces what is on the clipboard.
pub(crate) fn set(hwnd: HWND, text: &str) -> Result<()> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = Open::new(hwnd)?;
    // SAFETY: the block has room for the text; once `SetClipboardData` took it, it belongs to Windows, before that it
    // is freed here.
    unsafe {
        EmptyClipboard()?;
        let block = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
        let to = GlobalLock(block).cast::<u16>();
        if to.is_null() {
            let _ = GlobalFree(Some(block));
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
        let _ = GlobalUnlock(block);
        if let Err(e) = SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(block.0))) {
            let _ = GlobalFree(Some(block));
            return Err(e);
        }
    }
    Ok(())
}
