# CaseControl design system

**Status: decided.** The owner chose the panel next to the clock on 2026-12-26 from three drafts that could be used
(ADR 0001 #50). It replaces the window with sidebar and pages. What was decided before and still holds is listed under
[Decisions](#decisions).

Where it lives:

- `crates/cc-ui/src/theme.rs`: the tokens, the one source of truth for colours, type and sizes.
- `crates/cc-ui/src/widgets.rs`: the controls. Views use them and do not style their own.
- `crates/cc-ui/src/icons.rs`: the icons.
- `apps/desktop/src/ui/`: the views, and what only CaseControl has (profile tiles, colour disc, picture of the LEDs).

This document has what the code does not say: the rules, and why something looks the way it does. Names in `code` are
the names in the code.

## Principles

1. **It is there for ten seconds.** Someone wants another colour, less light, or no light, and then goes on with what
   they did. All of that is in the first view, without opening anything.
2. **The lights are the only colour.** The panel is black and white. Saturated colour on it comes from profiles, the
   disc and the devices' own colours. The one exception: a muted red for errors and danger and a muted amber for
   warnings, as text and thin lines only.
3. **One set of controls.** What is chosen in the list, everything or one device, is what the controls above it act on.
   There is no second place that sets a colour or a brightness.
4. **Say only what is new.** No subtitle, hint or badge that repeats what the panel already shows. A thing that is as it
   should be is not mentioned; one that is not gets a line.
5. **Nothing is lost by trying.** Changes go out at once, Undo takes them back, and turning a light off keeps its
   colours. Only what cannot be taken back asks first.
6. **Nothing happens without a reason.** No animation, no polling, no redraw while nothing changes (ADR #49).

## The panel

- **Place:** 372 px wide (`WINDOW`), as high as its content and at most 880 px, 12 px away from the taskbar and the edge of
  the screen, in the corner of the clock, on the screen whose icon was clicked. It never leaves the screen and cannot be
  moved.
- **Opening and closing:** a click on the icon, also a second one. A click beside it and Escape in the first view close
  it too. It stays open while Windows asks for permission for something that was started in it. It is always on top and
  never in the taskbar.
- **Where it opens:** in the first view with everything chosen, or, within a minute after it was closed, where it was.
- **Height:** the lower edge stays where it is and the upper one follows the content. During a drag the height stays. When
  there is not enough room the list of devices scrolls, on a very low screen the whole view.
- Windows draws the round corners, the thin line around it and the shadow.

### First view

```
┌──────────────────────────────────────┐
│ [▒▒▒▒▒▒] [▒▒▒▒▒▒] [▒▒▒▒▒▒] [+]       │  profiles in their colours, the active one has a ring and a menu
│ Evening v  Focus   Movie night       │
│                                      │
│ Everything        ↶ [Solid v] [#hex] │  what is chosen, Undo, its effect, its colour as text
│ o              ___               o   │
│ o            /     \             o   │  the disc and ten quick colours beside it
│ o           |       |            o   │
│ o            \ ___ /             o   │
│ [☼ ████████████████████          80] │  brightness
│                                      │
│ Everything                      (on) │  the list: a click chooses
│ Mainboard      ▬▬▬▬▬▬▬▬     >   (on) │  its colours, its single LEDs, its light
│ Keyboard       Breathing    >   (on) │
│ 1 left alone v                       │
│ ──────────────────────────────────── │
│ 1 program interferes              ⚙  │
└──────────────────────────────────────┘
```

### The other views

They open in the same panel, with an arrow back at the top left; Escape, Alt+Left and the mouse's back button go back too.

- **Single LEDs** (`>` in a device's row): a picture of the device above the same disc and brightness bar. They act on what
  is selected in the picture, else on the whole device. A zone's row has its name, its number of LEDs where that can be
  changed, and a switch for its light. At the bottom "Device info" and a menu with what is needed rarely.
- **Settings:** one short list; what hardly anyone changes is folded under "Advanced".
- **Programs that interfere:** see [below](#other-programs).

### Where everything is

| What | Where |
|---|---|
| One colour, effect or brightness for all devices | first view, "Everything" chosen |
| The same for one device | first view, the device chosen |
| All off and on, one device off and on | the switches in the list |
| Single LEDs and zones, zones off, number of LEDs | `>` in the device's row |
| Colours, palette, speed, width, direction of an effect | below the disc while the effect runs |
| An effect over all devices as one, or on each alone | "Runs over", below the disc |
| The effects built into a device | the effect menu with that device chosen, below "Built into the device" |
| Profiles: switch, new, rename, duplicate, delete | tiles; the menu at the name of the active one; the digits 1 to 9; the icon's menu |
| Release a device, save to it, leave it alone | right-click on its row; the menu in its view |
| Release all devices | right-click on "Everything"; the icon's menu |
| Devices that are left alone or did not start | the fold below the list |
| Look for devices again, colour for new devices, start, sign-in, updates | Settings |
| Other lighting programs | the line at the bottom while one interferes; else Settings |

## Tokens

All in `theme.rs`. One neutral ramp without tint (R = G = B), plus the two status colours.

| Token | Value | Use |
|---|---|---|
| `LED_OFF` | `#0b0b0b` | a lamp that is off |
| `BG`, `ACCENT_TEXT` | `#151515` | the panel; text on the accent |
| `SURFACE` | `#1c1c1c` | menus, dialogs, tooltips, notices |
| `ROW_HOVER` | `#1e1e1e` | a row of a list under the pointer |
| `RAISED` | `#222222` | buttons and fields |
| `BORDER`, `TROUGH` | `#262626` | thin lines; the empty part of the brightness bar |
| `ROW_CHOSEN` | `#292929` | the chosen row |
| `HOVER` | `#2e2e2e` | buttons and menu entries under the pointer |
| `PRESSED`, `BORDER_STRONG` | `#383838` | held down; lines around menus and dialogs |
| `TEXT_DISABLED` | `#6e6e6e` | text that cannot be used now, slider tracks, the edge of a switch that is off |
| `TEXT_FAINT` | `#8a8a8a` | placeholders |
| `TEXT_MUTED` | `#a0a0a0` | secondary text and icons |
| `TEXT`, `ACCENT`, `FOCUS` | `#ededed` | text; what is chosen or on; the focus ring |
| `ACCENT_HOVER` | `#ffffff` | the accent under the pointer |
| `DANGER` | `#f07178` | errors and dangerous actions |
| `WARNING` | `#d9a94e` | warnings, a program that interferes |

- **Red and amber** are text, 1 px lines and the 3 px edge of a notice. Never fills or large areas.
- **Type:** Segoe UI Variable Text; Cascadia Mono or Consolas (`Font::mono`) for ids, hex values, paths and commands.
  `LG` 16 px bold for the title of a view and of dialogs, `MD` 14 px for everything, `SM` 12 px for second lines, names of
  zones and groups. Numbers that change have figures of equal width (`Font::tabular`).
- **Room:** 16 px at the sides (`SIDE`), 14 px between the parts of a view (`GAP`). Rows of lists are 35 px high and reach
  8 px further out (`OUT`), so that their text stands on the same line as everything else.
- **Corners** (`RADIUS`): 6 for buttons, fields, rows and tiles, 8 for menus, notices and the brightness bar, 10 for
  dialogs; `ROUND` for dots and switches.
- **Shadows** only under what lies over the panel (menu, dialog, tooltip, popover), and under the panel itself.
- **Icons:** every icon is a [Lucide](https://lucide.dev) icon, kept as path data in `icons.rs` and drawn as strokes, so
  it is sharp at every scale. They are grey. The control around an icon carries the name.

## Components

Every control has these states: under the pointer (one step lighter), held down, focused by keyboard, disabled
(`TEXT_DISABLED`, no reaction). Busy means: the label says what happens ("Closing…") and the control is disabled; no
spinner.

### Profile tiles

A tile shows the colours of its profile, one for each group of similar ones, ordered by hue so that they run into each
other without mud between them. Effects that bring their own colours only count when there is nothing else. A click
makes it active; there is no separate "apply". At most four stand next to each other, more wrap. The active one has the
ring and, at its name, the menu.

### Colour disc

- The angle is the hue, the distance from the middle the saturation, always at full light: how bright it is belongs to
  the bar below, not to the colour. Its outermost ring is all pure colour, so that pure colours are easy to hit.
- One mark shows the colour. If what is chosen has several, small marks show them, and the hex field says "Mixed";
  picking makes them one.
- Quick colours stand beside it because they are used most: white on top, then around the circle. The black one is
  "Off": for a whole device it turns the light off and keeps the colours, for single LEDs it is black.
- White lamps have no colour. Where only they are chosen the disc is dimmed and says "White only", so that the list
  below stays where it is.
- Keys: left and right turn the hue by 2 degrees, up and down change the saturation by 2 %, with Shift five times as much.

### Effects

- The menu has Solid and the effects of CaseControl (ADR #52), in the same order everywhere. With one device chosen, its
  own ones follow below a heading. White lamps are not offered the effects that only change the colour.
- Below the disc come its settings, one line each, the same names in the same order: Colours, Palette, Speed, the one
  setting that is special to it, Direction, Runs over. Only what the effect has. The disc changes the chosen colour.
- A new effect starts so that it is seen at once: with the colours the devices have, or with a palette that suits it.
- The rows and the picture of the LEDs show the effect as it runs, about 30 pictures a second while the panel is open.

### Brightness bar

As wide as the panel and 40 px high, because it is used most. The filled part is the value, which stands in it as a
number. It is the device's brightness, or everything's; both multiply. For white lamps, whose level is their only
property, the bar says how bright they really are. An effect that a device can only show at its own brightness disables
it and says so.

### Rows of devices

Icon, short name ("Keyboard"; the full one is in "Device info"), then what it shows: a band in the colours of its
zones, which moves with an effect of CaseControl, or the name of a built-in effect with its colours as dots. Then `>` for the single LEDs and the switch. The name of the
product only comes in when two devices are of the same kind.

### Picture of the LEDs

- **Shapes:** a keyboard is a grid of keys, a strip a row of dots, a zone that lights as one a small lamp in the line of its
  name. They fill the width: keys up to 44 px, dots between 10 and 24 px. Edges lie on whole device pixels.
- **Colour:** what the device shows at its brightness; dim lamps are drawn a little brighter than they are, as the eye
  sees them. Off is `LED_OFF`; a thin line keeps every LED visible.
- **Unknown colours** (an effect with its own colours, a device that cannot say what it shows) are empty outlines. Never
  draw white or black for a colour that is not known.
- **Selection:** a white outline with a gap. Click selects, dragging sweeps several, Ctrl adds, a zone's name selects the
  zone. With an effect that has one colour per zone, zones are selected. Nothing selected means the whole device.

### Switch, checkbox, segmented control

- A switch applies at once, flips at once and goes back when the change failed. In a list it stands at the right edge.
- A checkbox is a choice that a later button carries out ("Keep it from starting with Windows").
- A segmented control is for two to four short options that exclude each other (Direction).

### Buttons

32 px high, `small` 26 px. Labels are verbs that name the result ("Close all and keep them off"). At most one `primary`
per view. `danger` has red text and asks first, with Cancel focused. An icon alone only where every Windows user reads it
(back, more, settings, undo, look again); its name is required and shows as a tooltip.

### Fields

A fill one step lighter than the panel; focused, a white line and the ring. Right-click opens Cut, Copy, Paste and Select
all. A number field takes the value on Enter or when it is left, steps with the arrow keys and the wheel, and brings a
number out of range into it.

### Menu, select, popover, tooltip, dialog

- A menu opens at the pointer or under its button and stays inside the panel; one that is longer scrolls. Arrow keys move,
  Enter chooses, Escape closes. Everything in a context menu can also be reached another way.
- A select is as wide as what it shows and marks the chosen entry. "Mixed" and "Own lighting" can be shown but not chosen.
- A tooltip is the name behind an icon, or a text that was cut off. It is never the only place of something needed.
- A dialog asks a question as its title, says what happens and what cannot be undone, and repeats the action on its
  button. Only deleting a profile, writing to a device's memory and ending a single program ask.
- Escape and a click outside close all of them; the focus goes back to where it was.

### Notices

A box in the view: plain (something is done), with an amber edge (part of it is open) or with a red edge (it failed). It
says what happened and what to do next, goes with the next action, and errors can be copied. There are no toasts.

### Other programs

Three groups: what interferes, what else runs, what does not run. "Interferes" means that it lights the same devices, runs
or is a lighting suite that starts with Windows, can be closed, and nobody switched "Warn about it" off. The one button
closes all of them and keeps them from starting with Windows, with at most one question from Windows. Single ones can be
closed too. A row unfolds to what was found and how it starts. What was done is one sentence; what failed is named step
by step.

## States of a device

- **On:** CaseControl gives it its colours.
- **Off:** brightness 0, or everything it shows is black. The switch is off; the colours stay.
- **Released:** it shows its own light, by name when that can be read. Any change takes it back.
- **Left alone:** CaseControl does not touch it, whatever is done with everything else. It stands in the fold below the
  list; its switch takes it back. In the code this is "hidden" (ADR #26).
- **Out of order:** CaseControl stopped talking to it after errors. Its row has the warning icon; chosen, it says why and
  what to do.

## Words

- English, sentence case, verbs on buttons, no exclamation marks. British spelling ("colour").
- **No dot separators.** Never join facts with "·", "•" or "|". Put a second fact on its own line, or drop it.
- No restating helper text. Keep a hint only when it adds a fact the control does not show (a permission prompt, a side
  effect).
- Text is not selectable, except where people copy it into a search or a bug report (ADR #32): fields, errors, device ids,
  and the evidence about a program. Those use `Ui::text_select`.

## Accessibility

Contrast, WCAG 2.x:

| Foreground | on `BG` | on `SURFACE` | on `RAISED` | Target |
|---|---|---|---|---|
| `TEXT` | 15.60 | 14.56 | 13.59 | 4.5 text |
| `TEXT_MUTED` | 6.98 | 6.52 | 6.08 | 4.5 text |
| `TEXT_FAINT` | 5.29 | 4.94 | 4.61 | 4.5 text |
| `TEXT_DISABLED` | 3.58 | 3.34 | 3.12 | exempt (disabled); 3.0 as the edge of a switch |
| `DANGER` | 6.38 | 5.96 | 5.56 | 4.5 text |
| `WARNING` | 8.47 | 7.90 | 7.38 | 4.5 text |
| `BORDER_STRONG`, `BORDER` | 1.56, 1.21 | 1.45, 1.13 | 1.36, 1.05 | decorative; fields are marked by their fill (ADR #30) |

- **Focus:** a 2 px `FOCUS` ring around every control while the keyboard is used.
- **Keyboard:** everything works without a mouse, in reading order. Menus open with Shift+F10 or the Menu key, Ctrl+Z is
  Undo. Single LEDs cannot be selected by keyboard yet; zones can, through their names.
- **Targets** are at least 24 x 24 px; the quick colours look smaller than what can be clicked.
- **Screen readers** get every box with a name or a text, with its role, state and value, through Windows' UI Automation
  (`crates/cc-ui/src/a11y.rs`). The controls inside a row that is one itself are told after it. The tests click controls by
  the same names, so a control without a name cannot be tested.

## How to change something

1. **Look first.** Can an existing control or a variant of one do it? A variant beats a new control.
2. **A new control** goes into `widgets.rs`, named for what it is, with the fewest inputs the views need. Its name for
   screen readers is a required input.
3. **Use the tokens only.** A new token needs a row in the table above.
4. **Look at it** with 100, 125 and 200 % scale (`CASECONTROL_SCALE`) and in the real panel, see
   `.claude/skills/verify/SKILL.md`.
5. **Describe it here** if there is a rule the code does not show, and remove what it replaces in the same change.

## Decisions

Taken by the owner; the numbers are those of ADR 0001.

| # | Decision that holds |
|---|---|
| 19, 22 | Colours down to single LEDs; click, sweep and Ctrl select them. |
| 21 | Changes go out live, without a button to apply them. |
| 23, 30 | Greys without a tint; muted red and amber are the only other colours of the interface, as text and thin lines. |
| 32 | Text can be selected only where people copy it. |
| 35 | Brightness 0 is off. |
| 36, 37 | A device nothing is known about gets a colour from the settings. |
| 40 | One profile is always active, and every change is saved into it. |
| 41 | White lamps have a level each. |
| 43 | Lucide icons. |
| 49 | No transitions; nothing runs while nothing happens. |
| 50 | A panel next to the clock instead of a window. |
