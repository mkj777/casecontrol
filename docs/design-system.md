# CaseControl design system

**Status: decided** (ADR 0001 #30, which amends #23). The owner's choices are listed under
[Decisions](#decisions). Later choices of the owner are in ADR 0001 #36, #37, #40, #41 and #43 to #45. The native
interface (ADR 0001 #49) kept the look and the behaviour; what differs from the web version is listed under
[Native details](#native-details).

Where it lives:

- `crates/cc-ui/src/theme.rs`: the tokens, the one source of truth for colours, type and sizes.
- `crates/cc-ui/src/widgets.rs`: the controls. Pages use them and do not style their own.
- `crates/cc-ui/src/icons.rs`: the icons.
- `apps/desktop/src/ui/`: the pages, and what only CaseControl has (LED preview, colour picker, mode controls).

This document has what the code does not say: the rules, and why something looks the way it does. Names in `code` are
the names in the code.

## Principles

1. **The device is the colour.** The interface is neutral greys and white. Saturated colour on screen comes from LED
   previews and colour swatches (ADR #23). The one exception (ADR #30): a muted red for Faulted, errors and danger
   and a muted amber for warnings, as text and thin lines only. Nothing competes with the previews: no gradients,
   glows, glass, coloured accents, emoji or decorative icons. Where the owner asked for icons (ADR #44: sidebar,
   Lighting toolbar and device items; ADR #45: device view), they are monochrome Lucide icons in text colours.
2. **Few, large things with space around them** (ADR #15). Prefer one more scroll over one more column. Large
   spacing separates sections; lines are the exception.
3. **Calm native tool.** System font, Windows conventions (title bar buttons, toggle switches for settings that
   apply at once, context menus). Nothing moves on its own.
4. **Words carry meaning.** Status and danger are readable from the text alone; any visual cue is extra. The one
   exception is the [status icon](#status-icon) of a device or hidden zone (ADR #44, #45): a distinct shape per status,
   with the word as its tooltip and for screen readers.
5. **Every value comes from a token, every repeated pattern from a control.** If a page needs a value that is not
   a token, the tokens are wrong or the page is.
6. **Nothing happens without a reason.** No animation, no polling, no redraw while nothing changes (ADR #49).

## Tokens

All in `theme.rs`. One neutral ramp without tint (R = G = B), plus the two status colours.

| Token | Value | Use |
|---|---|---|
| `LED_OFF` | `#0b0b0b` | a lamp that is off |
| `BG`, `ACCENT_TEXT` | `#141414` | page background; text on the accent |
| `SURFACE` | `#1a1a1a` | sidebar, dialogs, menus, notices |
| `RAISED` | `#222222` | buttons, fields, tooltips, toast |
| `HOVER` | `#2a2a2a` | under the pointer |
| `PRESSED`, `BORDER` | `#2f2f2f` | held down; lines between things |
| `BORDER_STRONG` | `#3d3d3d` | lines around fields and overlays |
| `TEXT_DISABLED` | `#6e6e6e` | text that cannot be used now, slider tracks, edge of a switch, a field under the pointer |
| `TEXT_FAINT` | `#8a8a8a` | placeholders |
| `TEXT_MUTED` | `#a0a0a0` | descriptions, labels, hints, icons |
| `TEXT`, `ACCENT`, `FOCUS` | `#e8e8e8` | text; what is chosen or on; the focus ring |
| `ACCENT_HOVER` | `#ffffff` | the accent under the pointer |
| `DANGER` | `#f07178` | Faulted, errors, danger actions |
| `WARNING` | `#d4a54a` | warnings, a running conflict |

- **Surfaces:** each level is one step lighter. A thing on `SURFACE` goes to `RAISED` under the pointer, a thing on
  `RAISED` to `HOVER`.
- **Red and amber** are text, 1 px lines and the 3 px edge of a notice. Never fills or large areas, never inside the
  LED stage.
- **Spacing** is a multiple of 4 px: 8 inside a control and between icon and label, 12 between related things, 16
  inside a group, 24 between groups and as the padding of dialogs, 40 from the page header to the content, 56 between
  sections.
- **Type:** Segoe UI Variable Text; Cascadia Mono or Consolas (`Font::mono`) for ids, hex values, paths and commands.

  | Token | Size | Weight | Use |
  |---|---|---|---|
  | `XL` | 28 px | 600 | page title, one per page |
  | `LG` | 18 px | 400 or 600 | section titles and dialog titles (600); names in lists (400) |
  | `MD` | 15 px | 400 or 600 | body, controls; device names on Lighting (600) |
  | `SM` | 13 px | 400 | hints, metadata, badges, zone names |

  Running text stops at about 60 characters. Numbers that change have figures of equal width (`Font::tabular`) and a
  readout of fixed width, so nothing next to them moves. Sentence case everywhere ("Save to device").
- **Corners** (`RADIUS`): 6 for LED keys and small swatches, 10 for controls, menus and notices, 18 for device items and
  dialogs; `ROUND` for pills, dots and switches. The overview preview keeps 3 px key corners, since 6 px would turn
  its small keys into dots.
- **Elevation:** no shadows in the page, and no cards. Only overlays (menu, dialog, toast, popover, tooltip) have the
  one soft shadow.
- **Icons** (ADR #43): every icon is a [Lucide](https://lucide.dev) icon, kept as path data in `icons.rs` and drawn as
  strokes, so it is sharp at every scale. 16 px (`ICON`), 14 px in menus and for chevrons (`ICON_SM`), 14 px with thin
  strokes for the window buttons. The control around an icon carries the name.

## Layout

The window is at least 860 x 560 and opens at 1100 x 720 (logical pixels).

```
┌───────────────┬──────────────────────────────────────────────┐
│ ◉ CaseControl │  (drag region)                   ─   □   ✕   │  32 px, TITLEBAR
│               │                                              │
│ (i) Lighting  │   [Lighting controls]       [View actions]   │  toolbar row (optional)
│ (i) Conflicts │                                              │
│ (i) Settings  │   content                                    │
│               │                                              │
│ v0.1.0        │                                              │  version, bottom left
└───────────────┴──────────────────────────────────────────────┘
  220 px           56 px on both sides, 32 px in a window under 1100 px
```

- **Sidebar** 220 px, fixed. The content scrolls on its own; the sidebar and the window buttons stay put.
- **Page widths:** text pages (Conflicts, Settings) stop at 760 px, left aligned; settings rows at 640 px. The device
  pages are fluid up to 1440 px (ADR #28).
- **Lighting:** the devices stand in a grid of at most three columns, none narrower than 280 px: two at 860 and
  1100 px, three from about 1600 px. The toolbar is one row; under 964 px window width its left group takes the first
  row on its own and wraps.
- **Device view** (ADR #45): the header row, notices, the selection row, then the preview and to its right the settings
  column (300 px) behind a thin line, 32 px on both sides of it. The preview is centred in the area left of the line,
  so a device with few LEDs does not look lost. Under 700 px of content width the column drops below the preview.
  Notices of the header and the stage show under the header, notices of the column's controls in the column.

  ```
  <  [kbd] Keyboard  (v) (i)              [sun] ──●── 100 %  [eye] [...]

  All visible zones  [all] [none] [?]
                                       | [mode] Static (per LED) v
                                       | o o o o o o
               preview                 | o o o o (pip)
                                       |
                                       | LED count
                                       | Header
                                       | [ 30 ]  0 to 120
  ```

## Components

Every control has these states: under the pointer (one surface step up), held down, focused by keyboard, disabled
(`TEXT_DISABLED`, no reaction). Busy means: the label says what happens ("Scanning…") and the control is disabled; no
spinner.

### Shell, sidebar and title bar

- The app icon and "CaseControl" at the top of the sidebar are part of the drag region; double-clicking the strip at the
  top maximises. Nothing else goes into the strip.
- A page's entry is an icon and a word (Lighting, Conflicts, Settings), current and under the pointer `TEXT` on
  `RAISED`.
- The window buttons have Windows' behaviour, with the snap layouts over the maximise button. Close goes grey, not red
  (ADR #23), and hides the window to the notification area.

### Page header

- Lighting, Conflicts and Settings have no visible title (the sidebar shows it); the heading is there for screen
  readers. The toolbar row, if there is one, is the first thing on the page.
- The device view's header is one row: back, kind icon, name, status icon and "Device info"; at the right brightness,
  Show hidden and "More actions". The slider shrinks before anything wraps.
- A toolbar holds only controls that act at once. Take over all / Release all and the profile name are its only words.

### Device item

One device on Lighting (ADR #44): the LED preview directly on the page, below it kind icon, name and status icon, then
one line about what it shows. No kind or vendor text. The previews of a row stand on one line, so the names below them
line up. The whole item opens the device; under the pointer it is tinted and nothing else. A hidden item (Show hidden
on) is at 45 % opacity, does not open and keeps its menu. Right-click, Shift+F10 or the Menu key opens Hide / Unhide.

### Status icon

Active `CIRCLE_CHECK` (`TEXT`), Released `CIRCLE_DASHED` (`TEXT_MUTED`), Faulted `TRIANGLE_ALERT` (`DANGER`), Hidden
`EYE_OFF` (`TEXT_FAINT`). It shows what the engine reports, never a guess. The word is its tooltip and is read with the
name.

### Button

| Variant | Use |
|---|---|
| plain | almost everything |
| `primary` | the one main action of a view |
| `ghost` | low-weight actions in rows, zone names on the stage |
| `danger` | End process, Stop service, Delete, and the confirm button of their dialogs: plain with red text |

36 px high, `small` 28 px for rows and dense groups. Labels are verbs that name the result ("Release", "End process
OneApp.exe"). At most one `primary` per view. A danger action opens a dialog first, in which Cancel has the focus.

### Icon button

Only for actions every Windows user reads from the icon alone (close, back, help, "More actions", a chevron) and where
the owner chose it: Show hidden and Rescan on Lighting (ADR #44); Show hidden, "Device info", "More actions", Select
all and Select none in the device view (ADR #45); End process / Stop service in a row of Conflicts (ADR #43). Its name
is required and shows as a tooltip, also while it is disabled. A toggle keeps one name in both states.

### Tooltip and popover

- A tooltip is text only: the name behind an icon, or a short explanation behind a "?". It shows at once under the
  pointer and on keyboard focus, stays while the pointer is on it, and Escape closes it. It is never the only place of
  something a control needs. Text that is cut off shows in full after half a second.
- A popover (`popover`) is a small panel under its button, for facts people may want to copy ("Device info") and for the
  colour picker of a colour button. Escape and a click outside close it; Escape gives the focus back.

### Switch, checkbox, segmented control

- A switch is a setting that applies at once: label and hint left, switch right, the whole row can be clicked. It
  flips at once and goes back when the change failed.
- A checkbox is a choice that a later button carries out (the start dialog).
- A segmented control is for two to four short options that exclude each other (Direction). Longer lists are a select.

### Slider and number field

- A slider always shows its value. Changes go out live while dragging (ADR #21); what is saved is the value at the end
  of the gesture. Where the exact number matters (frame rate) a number field edits the same value.
- Every brightness control is the same labelled slider with a sun as its label. On a released device it takes over like
  every lighting control; if the engine cannot take the device over it is disabled with the hint "Set a colour or mode
  first."
- A number field takes the value on Enter or when it is left, and steps with the arrow keys and the wheel. A number out
  of range is brought into it; the range stays visible next to the field.

### Text field

A fill one step lighter than the page and a thin line; focused, the line is white and has the ring. Every field has a
name. Right-click opens Cut, Copy, Paste and Select all.

### Select, menu, menu button

- A select looks like a text field with a chevron and is as wide as its longest option. Its list looks like a menu and
  marks the chosen option.
- A menu opens at the pointer or under its button, stays inside the window and has one level. Arrow keys move, Enter
  chooses, Escape closes. A context menu's actions are also reachable another way or harmless.
- "More actions" collects the less common actions of a row or of the device. Its entries carry the words the buttons
  would have; the button is not there when there is nothing in it.

### Dialog

A question as the title ("Save to device?"), what happens and what cannot be undone as the text, Cancel first and
focused, and a confirm button that repeats the action. Focus stays inside and goes back to where it was. Escape and a
click beside it cancel, unless it is busy.

### Badge

A pill with a thin line and no fill. Only Conflicts has one: Running (`WARNING`) and Not running (`TEXT_MUTED`).

### Empty state, notice, toast

- An empty page says in one or two sentences why and what to do, with at most one button. No picture.
- A notice is a box on the page: plain, with an amber edge (part of something failed) or with a red edge (an action
  failed). It says what happened and what to do next, and goes with the next action. Its text can be selected.
- A toast (bottom right, five seconds, one at a time) is only for releases whose result is not visible where the user
  acted (ADR #36): "Device released" after hiding a driven device, "N devices released" after Release all. Never for
  errors.

### Conflicts list

One table for all groups, so the columns line up (ADR #43): status, name, affected devices, secondary actions, and last
End process / Stop service. What runs is grouped by severity, what does not run stands in one group at the end. Rows
are at least 72 px high with a line between them. A row unfolds to what was found; open rows stay open across a scan.
The result of an action shows under its row. Several targets with the same name are told apart by their process id.

### LED and key preview

The focus of the app (ADR #15): the most room and the fewest decorations.

- **Shapes:** rows of LEDs are round dots, a matrix is a grid of keys, a zone that lights as one is a rectangle. They
  grow with the stage (ADR #28) up to 28 px for dots and 160 x 80 px for single zones; on Lighting dots are 12 to 20 px
  and keys up to 28 px. Every row and zone is centred. Edges lie on whole device pixels.
- **Colour:** exactly what the device shows, without a transition. Off is `LED_OFF`; the thin line around every LED keeps
  it visible.
- **Unknown colours** (a released device that cannot say what it shows) are dashed outlines without a fill. Never draw
  white or black for a colour that is not known.
- **Selection:** a white outline with a gap. Click selects, dragging sweeps several, Ctrl adds; a zone's name selects
  the zone. Nothing selected means the whole device.
- **Hidden zones** (Show hidden on) are at 45 % opacity with the hidden icon next to the name and cannot be selected.
- No labels, glows, reflections or device photos in the stage.

### Colour picker

A row of quick colours, and behind the last circle (eyedropper icon, "Custom colour") a free picker: saturation and
value, hue, hex (ADR #20, #37). Arrow keys move by 2 %, with Shift by 10 %. The circle only folds the free picker out;
it does not sample the screen. The fallback colour in the Lighting toolbar is a circle that opens the same picker.

## Device states

- **Released** (the device shows its own lighting): the item's line and the mode menu name its own mode when it can be
  read ("Own lighting (Rainbow wave)", else "Own lighting"). Every control stays usable and takes the device over.
- **Off** (ADR #35): brightness 0 turns the lights off; the device stays Active.
- **Take over all / Release all** (ADR #41): one button. It reads "Take over all" while a released, visible device can
  still be taken over, else "Release all". A running action keeps its label, and the button the width of its longest
  label. Take over all uses for every device its last setting, else its own mode as read back, else the fallback colour
  (ADR #36).
- **Fallback colour** (ADR #37): only feeds later takeovers; changing it does not repaint a device. The "?" beside it
  explains it.
- **Rescan:** while it runs the toolbar is disabled (not the "?") and the devices are at 50 % opacity and do not react.

## Copy and filler

- **No dot separators.** Never join facts with "·" (or "•", "|"). Show a secondary fact on its own line, as a row of
  a key-value list, or drop it.
- **No restating helper text.** No subtitle, hint or note that repeats what the title, the label or the visible
  state already says. Keep a hint only when it adds a fact the control does not show (a range, a side effect, a
  permission prompt, a non-obvious gesture).
- **No confirmation notices for visible state.** The two release toasts (ADR #36) are the owner's exception.
- **No decorative bits.** No duplicate labels, ornaments or filler lines; controls that belong together sit in one
  row.
- English, sentence case, verbs on buttons, no exclamation marks.

## Text selection

Text is not selectable, except where people copy it into a search or a bug report (ADR #32): fields, notices of errors
and other failure texts, device ids, and the evidence of a conflict (names, paths, commands). Those use `Ui::text_select`.

## Accessibility

Contrast, WCAG 2.x:

| Foreground | on `BG` | on `SURFACE` | on `RAISED` | Target |
|---|---|---|---|---|
| `TEXT` `#e8e8e8` | 15.04 | 14.20 | 12.98 | 4.5 text |
| `TEXT_MUTED` `#a0a0a0` | 7.04 | 6.66 | 6.08 | 4.5 text |
| `TEXT_FAINT` `#8a8a8a` | 5.34 | 5.04 | 4.61 | 4.5 text |
| `TEXT_DISABLED` `#6e6e6e` | 3.61 | 3.41 | 3.12 | exempt (disabled); 3.0 as the edge of a switch |
| `DANGER` `#f07178` | 6.44 | 6.08 | 5.56 | 4.5 text |
| `WARNING` `#d4a54a` | 8.14 | 7.69 | 7.03 | 4.5 text |
| `BORDER_STRONG` `#3d3d3d` around fields | 1.70 | 1.60 | 1.46 | 3.0 control edge, **waived** (ADR #30) |
| `BORDER` `#2f2f2f` | 1.38 | 1.30 | 1.19 | decorative only |

- **Focus:** a 2 px `FOCUS` ring at 2 px distance around every control while the keyboard is used.
- **Keyboard:** everything works without a mouse, in reading order. Menus open with Shift+F10 or the Menu key. Single
  LEDs cannot be selected by keyboard yet; zones can, through their names.
- **Targets** are at least 24 x 24 px; controls are 28 or 36 px.
- **Screen readers** get every box with a name or a text, with its role, state and value, through Windows' UI
  Automation (`crates/cc-ui/src/a11y.rs`). Status is a word there, not only a colour or shape. The tests click controls
  by the same names, so a control without a name cannot be tested.

## Native details

What the native interface does differently from the web version up to 0.1.4 (ADR #49):

- Nothing fades: a control changes at once instead of within 120 ms (amends decision 10).
- The window appears at once, without Windows' fade-in.
- The scroll bar is a slim thumb over the page's edge, there only while something scrolls out of sight.
- The wheel scrolls 100 px per notch at once, without smoothing.
- The text cursor blinks for five seconds after the last key and then stays on, so an open field costs nothing.
- Emoji in a profile name are drawn in one colour.

## How to add a control

1. **Look first.** Can an existing control or a new variant of one do it? A variant beats a new control.
2. **Put it in `widgets.rs`**, named for what it is, with the fewest inputs the pages need. Its name for screen readers
   is a required input.
3. **Use the tokens only.** A new token needs a row in the tables above.
4. **Cover the states**, and look at it at 860 x 560 and at 100, 125 and 200 % scale (`CASECONTROL_SCALE`, see
   `.claude/skills/verify/SKILL.md`).
5. **Describe it here** if there is a rule the code does not show.
6. **Replace the copies** in the same change.

## Decisions

Taken by the owner on 2026-11-16 and recorded as ADR 0001 #30 (amends #23).

| # | Topic | Decision |
|---|---|---|
| 1 | Grey values | Neutral greys without a tint (the ramp above). |
| 2 | Text levels | Text, muted, faint, plus disabled. |
| 3 | Field borders | Subtle border plus a lighter fill; accepted below the WCAG 3:1 control-edge target; focus shows a white border and the focus ring. |
| 4 | Status and danger | Muted red `#f07178` for Faulted, errors and danger; muted amber `#d4a54a` for warnings such as a running conflict. The only non-grey UI colours; text and thin lines, never fills. |
| 5 | Danger button | Like secondary with red text; also the confirm button in danger dialogs. |
| 6 | Radius | 6 / 10 / 18. |
| 7 | Type | 13 / 15 / 18 / 28, Segoe UI Variable. |
| 8 | Control height | 36 px (`sm` 28 px). |
| 9 | Spacing names | Index = multiple of 4 px. |
| 10 | Motion | 120 ms on UI colours, no transition on LEDs. Amended by ADR #49: no transitions. |
| 11 | Preview stage | `--surface` card. Amended by ADR #45: no card, the preview sits on the page background. |
| 12 | Number field out of range | Clamp on commit, range hint stays visible. |
| 13 | Settings controls | Toggle switches, label left, switch right. |
| 14 | Page widths | Text pages 760 px, device pages fluid to 1440 px. |
| 15 | Component approach | Native elements styled globally, Vue components where there is structure or state. Amended by ADR #49: the controls of `cc-ui`. |
| 16 | Overlay shadow | One soft shadow for menus and dialogs. |
| 17 | Title bar | 32 px high, 46 px Segoe Fluent glyph buttons. Amended by ADR #43: Lucide icons. |
