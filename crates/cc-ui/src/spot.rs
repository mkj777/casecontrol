//! Where the panel stands: in the corner of the screen next to its icon in the notification area.
#![allow(unsafe_code)]

use std::mem::size_of;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};
use windows::core::w;

use crate::geom::IRect;

/// Room between the panel and the edges of the screen and the taskbar, in logical pixels.
const GAP: f32 = 12.0;
/// Dots per inch at 100 %.
const DPI: f32 = 96.0;

/// A corner of the part of a screen that the taskbar leaves free.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spot {
    /// The free part in device pixels.
    area: IRect,
    /// The right corner, not the left one.
    right: bool,
    /// The lower corner, not the upper one.
    pub(crate) bottom: bool,
    /// Device pixels per logical pixel on that screen.
    pub(crate) scale: f32,
}

impl Spot {
    /// The corner next to `icon`, the point where it was clicked; without one, the corner next to the clock.
    ///
    /// Asks Windows only for what it knows itself. The taskbar is a program of its own and may not answer.
    pub(crate) fn find(icon: Option<(i32, i32)>) -> Self {
        let bar = taskbar();
        // SAFETY: plain queries; the structures live through the calls.
        unsafe {
            let at = match (icon, &bar) {
                (Some((x, y)), _) => Some(POINT { x, y }),
                // the clock stands at the lower or the right end of the taskbar
                (None, Some((_, r))) => Some(POINT {
                    x: r.r - 1,
                    y: r.b - 1,
                }),
                (None, None) => None,
            };
            let monitor = match at {
                Some(p) => MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST),
                None => MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY),
            };
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..MONITORINFO::default()
            };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut dpi, mut same) = (0, 0);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let screen = irect(info.rcMonitor);
            let here = bar.filter(|b| b.0 == monitor).map(|b| b.1);
            let (x, y) = at.map_or((screen.r, screen.b), |p| (p.x, p.y));
            Self {
                area: free(screen, irect(info.rcWork), here),
                right: 2 * x >= screen.l + screen.r,
                bottom: 2 * y >= screen.t + screen.b,
                scale: dpi.max(96) as f32 / DPI,
            }
        }
    }

    /// How high the panel may get, in logical pixels.
    pub(crate) fn room(&self) -> f32 {
        (self.area.h() as f32 / self.scale - 2.0 * GAP).max(200.0)
    }

    /// The upper left corner of a panel of `w` x `h` device pixels.
    pub(crate) fn place(&self, w: i32, h: i32) -> (i32, i32) {
        let gap = (GAP * self.scale).round() as i32;
        let a = self.area;
        let x = if self.right { a.r - gap - w } else { a.l + gap };
        let y = if self.bottom { a.b - gap - h } else { a.t + gap };
        (x.max(a.l), y.max(a.t))
    }
}

fn irect(r: RECT) -> IRect {
    IRect::new(r.left, r.top, r.right, r.bottom)
}

/// The main taskbar: the screen it is on, and where.
fn taskbar() -> Option<(HMONITOR, IRect)> {
    let mut r = RECT::default();
    // SAFETY: plain queries about another window; `r` lives through the call.
    unsafe {
        let bar: HWND = FindWindowW(w!("Shell_TrayWnd"), None).ok()?;
        GetWindowRect(bar, &mut r).ok()?;
        Some((MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), irect(r)))
    }
}

/// The part of `screen` the taskbar `bar` leaves free. Usually that is `work`; a taskbar that hides itself takes no
/// room there, but it comes back over the panel, so its room is left free all the same.
fn free(screen: IRect, work: IRect, bar: Option<IRect>) -> IRect {
    let mut out = work;
    let Some(bar) = bar.filter(|b| !b.is_empty()) else {
        return out;
    };
    // no taskbar is thicker than that; if its window is, another program has changed it
    let thick = |own: i32, of: i32| own.min(of / 8);
    if bar.w() >= bar.h() {
        let high = thick(bar.h(), screen.h());
        // a hidden one lies just outside of the screen; its middle still tells the side
        if bar.t + bar.b >= screen.t + screen.b {
            if work.b == screen.b {
                out.b -= high;
            }
        } else if work.t == screen.t {
            out.t += high;
        }
    } else {
        let wide = thick(bar.w(), screen.w());
        if bar.l + bar.r >= screen.l + screen.r {
            if work.r == screen.r {
                out.r -= wide;
            }
        } else if work.l == screen.l {
            out.l += wide;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: IRect = IRect::new(0, 0, 2560, 1440);

    fn spot(area: IRect, right: bool, bottom: bool) -> Spot {
        Spot {
            area,
            right,
            bottom,
            scale: 1.25,
        }
    }

    #[test]
    fn the_panel_stands_in_the_corner_with_a_gap() {
        let work = IRect::new(0, 0, 2560, 1380);
        assert_eq!(
            spot(work, true, true).place(465, 800),
            (2560 - 15 - 465, 1380 - 15 - 800)
        );
        assert_eq!(spot(work, false, true).place(465, 800), (15, 1380 - 15 - 800));
        assert_eq!(spot(work, true, false).place(465, 800), (2560 - 15 - 465, 15));
        assert_eq!(spot(work, true, true).room(), 1380.0 / 1.25 - 24.0);
    }

    #[test]
    fn a_panel_larger_than_the_screen_begins_at_its_corner() {
        let small = IRect::new(100, 50, 400, 300);
        assert_eq!(spot(small, true, true).place(465, 800), (100, 50));
    }

    #[test]
    fn a_taskbar_that_takes_room_is_already_left_out() {
        let work = IRect::new(0, 0, 2560, 1380);
        let bar = IRect::new(0, 1380, 2560, 1440);
        assert_eq!(free(SCREEN, work, Some(bar)), work);
        assert_eq!(free(SCREEN, work, None), work);
    }

    #[test]
    fn a_taskbar_that_hides_itself_keeps_its_room() {
        let gone = |bar: IRect| free(SCREEN, SCREEN, Some(bar));
        // out of sight below the screen, and slid in
        assert_eq!(
            gone(IRect::new(0, 1438, 2560, 1498)),
            IRect::new(0, 0, 2560, 1380)
        );
        assert_eq!(
            gone(IRect::new(0, 1380, 2560, 1440)),
            IRect::new(0, 0, 2560, 1380)
        );
        assert_eq!(gone(IRect::new(0, -58, 2560, 2)), IRect::new(0, 60, 2560, 1440));
        assert_eq!(gone(IRect::new(-60, 0, 2, 1440)), IRect::new(62, 0, 2560, 1440));
        assert_eq!(
            gone(IRect::new(2558, 0, 2620, 1440)),
            IRect::new(0, 0, 2498, 1440)
        );
        // a window as large as the screen is no measure for it
        assert_eq!(gone(SCREEN), IRect::new(0, 0, 2560, 1260));
    }

    #[test]
    fn every_computer_has_a_corner() {
        let s = Spot::find(None);
        assert!(s.scale >= 1.0 && s.room() >= 200.0, "{s:?}");
    }
}
