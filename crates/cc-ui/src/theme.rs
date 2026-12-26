//! The design tokens (docs/design-system.md): one dark theme, greys and white, colour only for warnings and errors.

use crate::geom::Color;
use crate::text::Font;

/// Page background.
pub const BG: Color = Color::rgb(0x14_1414);
/// Sidebar, dialogs, menus.
pub const SURFACE: Color = Color::rgb(0x1A_1A1A);
/// Buttons and fields.
pub const RAISED: Color = Color::rgb(0x22_2222);
/// Under the pointer.
pub const HOVER: Color = Color::rgb(0x2A_2A2A);
/// Held down; also thin lines.
pub const PRESSED: Color = Color::rgb(0x2F_2F2F);
/// Thin lines between things.
pub const BORDER: Color = PRESSED;
/// Lines around panels and fields.
pub const BORDER_STRONG: Color = Color::rgb(0x3D_3D3D);
/// Text that cannot be used now, tracks of sliders.
pub const TEXT_DISABLED: Color = Color::rgb(0x6E_6E6E);
/// Placeholders.
pub const TEXT_FAINT: Color = Color::rgb(0x8A_8A8A);
/// Secondary text and icons.
pub const TEXT_MUTED: Color = Color::rgb(0xA0_A0A0);
/// Text.
pub const TEXT: Color = Color::rgb(0xE8_E8E8);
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
pub const WARNING: Color = Color::rgb(0xD4_A54A);
/// The keyboard focus.
pub const FOCUS: Color = TEXT;
/// Behind selected text.
pub const SELECTION: Color = Color(0x60FF_FFFF);
/// Over the page while a dialog is open.
pub const BACKDROP: Color = Color(0x9900_0000);
/// The shadow of panels.
pub const SHADOW: Color = Color(0x7300_0000);

/// Small text.
pub const SM: Font = Font::px(13);
/// Text.
pub const MD: Font = Font::px(15);
/// Section titles and names.
pub const LG: Font = Font::px(18).tight();
/// Page titles.
pub const XL: Font = Font::px(28).tight().bold();

/// Small, medium, large corners.
pub const RADIUS: [f32; 3] = [6.0, 10.0, 18.0];
/// A corner that makes a circle or a pill.
pub const ROUND: f32 = 999.0;
/// Height of buttons and fields.
pub const CONTROL: f32 = 36.0;
/// Height of small buttons and menu entries.
pub const CONTROL_SM: f32 = 28.0;
/// Height of the strip at the top that takes the place of a title bar.
pub const TITLEBAR: f32 = 32.0;
/// Side of icon buttons.
pub const ICON_BUTTON: f32 = 32.0;
/// Side of icons.
pub const ICON: f32 = 16.0;
/// Side of small icons.
pub const ICON_SM: f32 = 14.0;
/// Width of menus, at least.
pub const MENU_MIN: f32 = 180.0;
/// Width of dialogs.
pub const DIALOG: f32 = 480.0;
/// Width of panels, at most.
pub const POPOVER: f32 = 320.0;
/// Width of tooltips, at most.
pub const TOOLTIP: f32 = 280.0;
