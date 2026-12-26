//! The app's own icon in the sidebar: `icons/app-icon.svg` as shapes, so it is sharp at every scale without a picture.

use cc_ui::geom::Color;
use cc_ui::icon::Icon;
use cc_ui::style::Style;
use cc_ui::ui::Ui;

/// Side of the icon.
pub const SIDE: f32 = 24.0;

static BLADES: Icon = Icon(
    "M10.369 9.825 C9.553 6.562 11.184 4.387 13.903 4.116 C12.816 6.019 12.544 8.194 13.631 9.825 Z \
     M14.699 11.675 C17.932 12.6 19 15.1 17.877 17.59 C16.772 15.697 15.024 14.374 13.068 14.5 Z \
     M10.932 14.5 C8.514 16.838 5.815 16.513 4.22 14.294 C6.412 14.284 8.432 13.432 9.301 11.675 Z",
);
static RING: Icon = Icon("M3.028 12a8.972 8.972 0 1 0 17.944 0a8.972 8.972 0 1 0 -17.944 0");
static HUB: Icon = Icon("M10.369 12a1.631 1.631 0 1 0 3.262 0a1.631 1.631 0 1 0 -3.262 0");
/// Width of the ring's line.
const LINE: f32 = 1.0875;

/// Adds the icon.
pub fn icon(ui: &mut Ui) {
    let shapes = [
        (&BLADES, 0.0, Color::rgb(0xF4_F5F7)),
        (&RING, LINE, Color::rgb(0x23_C6DC)),
        (&HUB, 0.0, Color::rgb(0xFF_C233)),
    ];
    let back = Style::row()
        .size(SIDE, SIDE)
        .rigid()
        .radius(5.25)
        .bg(Color::rgb(0x3A_3F4A));
    ui.boxed(back, |ui| {
        for (icon, stroke, color) in shapes {
            ui.boxed(Style::row().at(0.0, 0.0), |ui| {
                ui.icon_thick(icon, SIDE, stroke, color)
            });
        }
    });
}
