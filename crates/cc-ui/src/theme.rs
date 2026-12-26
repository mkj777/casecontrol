//! The design tokens (docs/design-system.md): one dark theme, greys and white. Colour belongs to the lights; besides
//! them only warnings and errors have one.

use crate::geom::Color;
use crate::text::Font;

/// Background of the panel.
pub const BG: Color = Color::rgb(0x15_1515);
/// Menus, dialogs and tooltips.
pub const SURFACE: Color = Color::rgb(0x1C_1C1C);
/// Buttons and fields.
pub const RAISED: Color = Color::rgb(0x22_2222);
/// Buttons and entries of menus under the pointer.
pub const HOVER: Color = Color::rgb(0x2E_2E2E);
/// Buttons held down.
pub const PRESSED: Color = Color::rgb(0x38_3838);
/// A row of a list under the pointer.
pub const ROW_HOVER: Color = Color::rgb(0x1E_1E1E);
/// The chosen row of a list.
pub const ROW_CHOSEN: Color = Color::rgb(0x29_2929);
/// The empty part of a brightness bar.
pub const TROUGH: Color = Color::rgb(0x26_2626);
/// Thin lines between things.
pub const BORDER: Color = Color::rgb(0x26_2626);
/// Lines around what lies over the page.
pub const BORDER_STRONG: Color = Color::rgb(0x38_3838);
/// Text that cannot be used now, tracks of sliders, switches that are off.
pub const TEXT_DISABLED: Color = Color::rgb(0x6E_6E6E);
/// Placeholders.
pub const TEXT_FAINT: Color = Color::rgb(0x8A_8A8A);
/// Secondary text and icons.
pub const TEXT_MUTED: Color = Color::rgb(0xA0_A0A0);
/// Text.
pub const TEXT: Color = Color::rgb(0xED_EDED);
/// What is chosen or on.
pub const ACCENT: Color = TEXT;
/// The accent under the pointer.
pub const ACCENT_HOVER: Color = Color::rgb(0xFF_FFFF);
/// Text on the accent.
pub const ACCENT_TEXT: Color = BG;
/// A lamp that is off.
pub const LED_OFF: Color = Color::rgb(0x0B_0B0B);
/// Errors and dangerous actions.
pub const DANGER: Color = Color::rgb(0xF0_7178);
/// Warnings.
pub const WARNING: Color = Color::rgb(0xD9_A94E);
/// The keyboard focus.
pub const FOCUS: Color = TEXT;
/// Behind selected text.
pub const SELECTION: Color = Color(0x60FF_FFFF);
/// Over the page while a dialog is open.
pub const BACKDROP: Color = Color(0xB300_0000);
/// The shadow of what lies over the page.
pub const SHADOW: Color = Color(0x7300_0000);

/// Small text.
pub const SM: Font = Font::px(12);
/// Text.
pub const MD: Font = Font::px(14);
/// Titles.
pub const LG: Font = Font::px(16).tight().bold();

/// Small, medium, large corners.
pub const RADIUS: [f32; 3] = [6.0, 8.0, 10.0];
/// A corner that makes a circle or a pill.
pub const ROUND: f32 = 999.0;
/// Height of buttons and fields.
pub const CONTROL: f32 = 32.0;
/// Height of small buttons and fields and of the entries of menus.
pub const CONTROL_SM: f32 = 26.0;
/// Side of icon buttons.
pub const ICON_BUTTON: f32 = 26.0;
/// Side of icons.
pub const ICON: f32 = 16.0;
/// Side of small icons.
pub const ICON_SM: f32 = 14.0;
/// Width of menus, at least.
pub const MENU_MIN: f32 = 150.0;
/// Width of dialogs, at most.
pub const DIALOG: f32 = 400.0;
/// Width of panels over the page, at most.
pub const POPOVER: f32 = 320.0;
/// Width of tooltips, at most.
pub const TOOLTIP: f32 = 260.0;
