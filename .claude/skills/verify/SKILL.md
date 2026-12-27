---
name: verify
description: Start CaseControl with sample devices, or its website, use it like a person and take pictures of it. Use it before calling a visible change done.
---

# Try CaseControl

Always use a build with the cargo feature `demo`. It has sample devices, profiles and programs, and never touches a real
device, task, process or setting, whatever it is started with. A build without it works on the user's real PC: do not
start one, and never run an installer or uninstaller under the real name (step 6).

1. Check everything with `bash scripts/check.sh`, or a part of it: `bash scripts/check.sh lint tests`.
2. Build and use the app. The names are the ones on screen; the step `tree` lists them:

   ```
   cargo build --locked -p casecontrol-desktop --features demo
   pwsh scripts/drive.ps1 -Out <folder> -Do 'shot home; click Keyboard; click Red; shot red; click "Single LEDs of Keyboard"; shot leds; key Escape; click Settings; shot settings'
   ```

   All steps are listed at the top of the script. It runs on a desktop nobody sees, so nothing pops up in front of the
   user, and it works while the PC is locked. Every run starts with fresh sample data; with `-Data <folder>` the next run
   goes on where the last one ended.
3. Look at the pictures. They show only sample data, so they can go into a pull request.
4. Pictures of every view, menu and dialog at once, as BMP files:

   ```
   CASECONTROL_PICTURES=<Windows path of a folder> cargo nextest run -p casecontrol-desktop --features demo tour
   ```

   `CASECONTROL_SCALE=1`, `1.5` or `2` shows how it looks at another screen scale (1.25 is the default).
5. What needs the real desktop: the round corners and the shadow (Windows draws them), the place next to the clock, closing
   by a click beside the panel, and measuring that nothing runs while nothing happens. `-Here` uses the desktop in use; ask
   first, or do it while nobody is at the PC. For the last one start the demo app with `--hidden` and compare its CPU time
   (`(Get-Process -Id <id>).TotalProcessorTime`) after a minute. It stays the same.
6. The installer: `bash scripts/installer.sh` builds the real one; do not run that one. To try a change to it, build it
   under another name around a demo build, and start setup and uninstaller from PowerShell (Git Bash turns `/S` into a
   path):

   ```
   target/nsis-3.13/makensis.exe -V2 -WX -DVERSION=0.0.1 "-DPRODUCT=CaseControl Trial" -DID=casecontrol.trial \
     "-DAPP=$(cygpath -wa target/debug/casecontrol-desktop.exe)" "-DOUT=$(cygpath -wa target/trial-setup.exe)" \
     apps/desktop/installer/casecontrol.nsi
   ```

## Try the website

It is in `apps/website` and has nothing to do with real devices. Everything runs headless.

1. `bash scripts/check.sh website` checks all of it. While working, in `apps/website`: `npm run lint`, `npm run types`,
   `npm run unit`, and after `npm run build` one part of the browser tests, such as `npx playwright test --project=phone`.
   The projects `desk` and `desk on a phone` use the graphics card; only with `CI=1` the processor calculates the 3D desk,
   which can slow the whole computer down. Run one test command at a time, with the one worker that is set.
2. `npm run build`, then `npm run serve` shows the finished site on http://localhost:4173 with the headers it has on Vercel.
   `?desk=always` shows the 3D desk even without a graphics card. `[data-desk]` says what it does: `running`, `still`,
   `paused` or `picture`.
3. Photograph it with Playwright's Chromium; `--enable-gpu --use-angle=d3d11` uses the graphics card. Look at a desktop
   (1440 x 900) and a phone (390 x 844).
4. `SITE=https://<address> npx playwright test` and `SITE=https://<address> npm run lighthouse` try a deployed version.
5. When the look of the desk or the panel changes, make the pictures in `public/` again: `scripts/pictures.mjs` says how.

What needs the real devices is in `docs/testing-hardware.md` and is for the owner.
