//! The native interface toolkit of CaseControl.
//!
//! One thread, one Win32 window, no graphics driver: [`canvas`] paints pixels, [`text`] asks DirectWrite for glyphs.
//! Nothing here runs on its own. Without input there is no timer, no frame and no wake-up (ADR 0001 #49).
#![cfg(windows)]

mod a11y;
pub mod canvas;
mod clipboard;
pub mod field;
pub mod geom;
pub mod icon;
pub mod icons;
mod layout;
mod paint;
pub mod scene;
mod spot;
pub mod stage;
pub mod style;
pub mod text;
pub mod theme;
pub mod tray;
pub mod ui;
pub mod widgets;
pub mod window;
