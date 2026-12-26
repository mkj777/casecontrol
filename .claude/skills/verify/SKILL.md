---
name: verify
description: Start CaseControl with sample devices, use it like a person and take pictures of the whole window. Use it before calling a visible change done.
---

# Try CaseControl

Always use a build with the cargo feature `demo`. It has sample devices, profiles and programs, and never touches a real
device, task, process or setting, whatever it is started with. A build without it works on the user's real PC: do not
start one, and never run an installer or uninstaller under the real name (step 5).

1. Check everything with `bash scripts/check.sh`, or a part of it: `bash scripts/check.sh lint tests`.
2. Build and use the app. The names are the ones on screen; the step `tree` lists them:

   ```
   cargo build -p casecontrol-desktop --features demo
   pwsh scripts/drive.ps1 -Out <folder> -Do 'shot lighting; click "Wooting 60HE"; click Mode; shot mode; key Escape; click Conflicts; shot conflicts'
   ```

   All steps are listed at the top of the script. It works while the PC is locked and leaves the mouse alone. Every run
   starts with fresh sample data; with `-Data <folder>` the next run goes on where the last one ended.
3. Look at the pictures. They show only sample data, so they can go into a pull request.
4. Pictures of every page, menu and dialog at once, as BMP files:

   ```
   CASECONTROL_PICTURES=<Windows path of a folder> cargo nextest run -p casecontrol-desktop tour
   ```

   `CASECONTROL_SCALE=1`, `1.5` or `2` shows how it looks at another screen scale (1.25 is the default).
5. The installer: `bash scripts/installer.sh` builds the real one; do not run that one. To try a change to it, build it
   under another name around a demo build, and start setup and uninstaller from PowerShell (Git Bash turns `/S` into a
   path):

   ```
   target/nsis-3.13/makensis.exe -V2 -WX -DVERSION=0.0.1 "-DPRODUCT=CaseControl Trial" -DID=casecontrol.trial \
     "-DAPP=$(cygpath -wa target/debug/casecontrol-desktop.exe)" "-DOUT=$(cygpath -wa target/trial-setup.exe)" \
     apps/desktop/installer/casecontrol.nsi
   ```
6. To see that nothing runs while nothing happens: start the demo app with `--hidden` and compare its CPU time
   (`(Get-Process -Id <id>).TotalProcessorTime`) after a minute. It stays the same.

What needs the real devices is in `docs/testing-hardware.md` and is for the owner.
