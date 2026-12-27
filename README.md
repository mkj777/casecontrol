# CaseControl

A native Windows app that detects RGB-capable PC hardware and sets its colours, shows which other software competes
for the same devices, and coexists with FanControl. It lives next to the clock: a click on its icon opens a small panel
with everything in it. One small Rust program with its own Win32 interface: it is on screen at once, and while nothing
happens it uses nothing. Twelve effects, the same on every device, run over all of them together or on each alone.
No ads, no telemetry, no kernel driver, no admin rights; the only
network access is the signed auto-update from GitHub releases and, if you switch it on, your own Home Assistant.

`docs/architecture.md` describes how it works, `docs/decisions/0001-project-decisions.md` what was decided and why, and
`docs/design-system.md` how it looks. Research behind the design is in `docs/research/`. `docs/build-plan.md` and
`docs/briefs/` are history: they led to the versions up to 0.1.4, which used Tauri and Vue.

## Layout

| Path | Purpose |
|---|---|
| `crates/cc-core` | device model, effects, controller and backend traits (no I/O) |
| `crates/cc-hid` | HID transport on Windows' own calls, scripted fake for tests, hot-plug, named-mutex guard |
| `crates/cc-nvapi` | dynamic NvAPI binding for GPU illumination |
| `crates/cc-drivers` | device drivers |
| `crates/cc-conflicts` | conflicting-software catalog, scanners, opt-in actions |
| `crates/cc-system` | Windows glue: tasks, end of the session, one instance, device lock, accounts, HTTPS |
| `crates/cc-config` | settings and profiles |
| `crates/cc-engine` | runtime: detection, device threads, frame scheduler |
| `crates/cc-mqtt` | small MQTT client for the connection to Home Assistant |
| `crates/cc-ui` | the interface toolkit: window, layout, drawing, text, controls |
| `crates/cc-demo` | sample devices, profiles and programs, for trying the app without touching anything real |
| `apps/desktop` | the app and its installer |
| `apps/website` | the website, [casecontrol.maximiliankielholz.de](https://casecontrol.maximiliankielholz.de) |
| `scripts` | the checks, the installer and its signature, trying the app |
| `reference/openrgb` | GPLv2 sources copied for protocol reference |

## Home Assistant

Every device can be a lamp in Home Assistant, with colour, brightness and the twelve effects. It needs an MQTT broker (such
as Mosquitto) and Home Assistant's MQTT integration. Then switch on "Home Assistant" in CaseControl's settings and enter
the broker's address, user and password. The lamps appear by themselves; while CaseControl is not running they are
unavailable. The connection is not encrypted, so only brokers in your own network are accepted. The password is stored readable in
your own settings file, so use a user that is only for CaseControl. That user needs to write `homeassistant/device/+/config`
and to read and write `casecontrol/#`.

## Build and check

```
bash scripts/check.sh                                 # everything CI checks: format, lint, tests, dependencies, website
bash scripts/check.sh website                         # only the website
cargo run -p casecontrol-desktop --features demo      # the app with sample devices; touches nothing real
cargo run -p casecontrol-desktop                      # the app with your devices
bash scripts/installer.sh                             # the setup, in target/release
```

`check.sh` needs [cargo-nextest](https://nexte.st) and [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), and
[Node.js](https://nodejs.org) 24 or later for the website. The website alone: `npm ci` and `npm run dev` in `apps/website`; what it has
to do is in `apps/website/PRD.md`.
How to click through the app and photograph it from a script is in `.claude/skills/verify/SKILL.md`.

Read-only hardware probes (never run in CI):

```
cargo run -p cc-hid --example list_hid
cargo run -p cc-conflicts --example scan
cargo run -p cc-nvapi --example dump_illum
```

## Rules that every change keeps

- Devices are opened shared, never exclusively; every driver restores the firmware mode on `release()`.
- `unsafe` lives only in the modules that talk to Windows or a driver (listed under "Security posture" in
  `docs/architecture.md`), each block with a `// SAFETY:` comment.
- The app reaches the user's folders, devices, tasks and programs only through `apps/desktop/src/world.rs`.
- No test opens a real device, loads NvAPI, terminates a process, stops a service or writes the registry.
- Nothing reaches `main` without the CI workflow passing.

## Licence and credits

CaseControl is copyright Maximilian Kielholz and licensed under the GNU General Public License, version 2 or (at your
option) any later version (`GPL-2.0-or-later`); the full text is in `LICENSE`. The device drivers are modified ports
of [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (Adam Honse and contributors, GPL-2.0-or-later); the
app's icons come from [Lucide](https://lucide.dev) (ISC, some from Feather under MIT). Details are in `NOTICE.md`.
