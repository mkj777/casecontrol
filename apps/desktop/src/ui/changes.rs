//! What the user changes about the devices, on its way to them (ADR 0001 #50).
//!
//! Colours and the effects CaseControl calculates go to the engine at once. A hardware mode has to wait for the device, so it goes out in a job; while one is
//! under way only the newest change waits behind it. Until the device has it, the panel shows what was asked for
//! ([`Line::wish`]), so that no older news from the device moves a control back.
//!
//! One click can change every device, and the active profile keeps every change. So the last changes can be undone.

use std::collections::BTreeMap;

use cc_core::{DeviceId, Effect, ModeState, Rgb};
use cc_engine::Snapshot;

use super::App;
use crate::commands;
use crate::core::Core;

/// How many changes can be undone.
const UNDO: usize = 20;

/// What a device is asked to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    Colors(Vec<Rgb>),
    Mode(ModeState),
    Effect(Effect),
}

/// What waits until every change is with the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Task {
    /// Turns the light of a zone off or on, by its name.
    ZoneOff(String, bool),
    /// Gives a zone another number of LEDs.
    Resize(usize, usize),
    Save,
    Release,
    /// Stops or starts controlling the device.
    Leave(bool),
}

/// The changes of one device that are under way.
#[derive(Debug, Default)]
pub struct Line {
    pub wish: Option<Wish>,
    /// A mode is on its way to the device.
    sending: bool,
    waiting: Option<Wish>,
    /// Waits for `sending`.
    next: Option<Task>,
    /// A task is being done.
    pub busy: bool,
}

/// Everything under way, and what can be undone.
#[derive(Debug, Default)]
pub struct Changes {
    lines: BTreeMap<DeviceId, Line>,
    /// What the devices showed before each of the last changes.
    before: Vec<Snapshot>,
    /// A drag is changing something: all of it is one change.
    dragging: bool,
    undoing: bool,
}

impl App {
    /// The changes of a device that are under way.
    pub(super) fn line(&self, id: &DeviceId) -> Option<&Line> {
        self.changes.lines.get(id)
    }

    /// Whether a task of the device is being done.
    pub(super) fn is_busy(&self, id: &DeviceId) -> bool {
        self.line(id).is_some_and(|l| l.busy)
    }

    /// Shows `wish` on a device.
    pub(super) fn ask(&mut self, id: &DeviceId, wish: Wish) {
        (self.error, self.notice) = (None, None);
        let line = self.changes.lines.entry(id.clone()).or_default();
        line.wish = Some(wish.clone());
        line.waiting = Some(wish);
        self.send(id);
    }

    /// Sends what waits, unless something is under way.
    fn send(&mut self, id: &DeviceId) {
        let Some(line) = self.changes.lines.get_mut(id).filter(|l| !l.sending) else {
            return;
        };
        match line.waiting.take() {
            Some(Wish::Colors(colors)) => {
                line.wish = None;
                let sent = commands::set_direct(&self.core.state, id, colors);
                self.failed(id, sent);
            }
            Some(Wish::Effect(effect)) => {
                line.wish = None;
                let sent = commands::set_effect(&self.core.state, id, effect);
                self.failed(id, sent);
            }
            Some(Wish::Mode(mode)) => {
                line.sending = true;
                let to = id.clone();
                let work = move |core: &Core| (commands::set_mode(&core.state, &to, mode), to);
                self.core.job("cc-mode", work, |app, (sent, id)| {
                    let line = app.changes.lines.entry(id.clone()).or_default();
                    line.sending = false;
                    // a newer change says itself whether it worked
                    if line.waiting.is_none() {
                        app.failed(&id, sent);
                    }
                    app.send(&id);
                });
                return;
            }
            None => line.wish = None,
        }
        let next = self.changes.lines.get_mut(id).and_then(|l| l.next.take());
        self.read_device(id);
        if let Some(task) = next {
            self.run(id, task);
        }
    }

    /// Does `task` once every change is with the device; letting go of it drops the ones that wait.
    pub(super) fn start(&mut self, id: &DeviceId, task: Task) {
        (self.error, self.notice) = (None, None);
        match task {
            Task::Release => self.remember(true),
            // what the device showed before does not fit it any more
            Task::ZoneOff(..) | Task::Resize(..) | Task::Leave(_) => self.forget_changes(),
            Task::Save => {}
        }
        let line = self.changes.lines.entry(id.clone()).or_default();
        line.busy = true;
        if matches!(task, Task::Release | Task::Leave(true)) {
            line.waiting = None;
        }
        if line.sending {
            line.next = Some(task);
        } else {
            self.run(id, task);
        }
    }

    fn run(&mut self, id: &DeviceId, task: Task) {
        let (to, saves) = (id.clone(), task == Task::Save);
        let work = move |core: &Core| {
            let state = &core.state;
            let done = match task {
                Task::ZoneOff(zone, off) => commands::set_zone_hidden(state, &to, &zone, off),
                Task::Resize(zone, len) => commands::resize_zone(state, &to, zone, len),
                Task::Save => commands::save_to_hardware(state, &to),
                Task::Release => commands::release_device(state, &to),
                Task::Leave(on) => commands::set_device_hidden(state, &to, on)
                    // controlled again it lights up at once
                    .and_then(|()| {
                        if on {
                            Ok(())
                        } else {
                            commands::take_over(state, &to)
                        }
                    }),
            };
            (done, to)
        };
        self.core.job("cc-device", work, move |app, (done, id)| {
            app.changes.lines.entry(id.clone()).or_default().busy = false;
            app.read_devices();
            if saves && done.is_ok() {
                app.notice = Some(format!("Saved to {}.", app.name_of(&id)));
            }
            app.asking_to_save = None;
            app.failed(&id, done);
        });
    }

    /// Keeps what went wrong with a device to show it.
    fn failed(&mut self, id: &DeviceId, done: Result<(), String>) {
        if let Err(err) = done {
            self.error = Some(format!("{}: {err}", self.name_of(id)));
        }
    }

    // ---- undo -------------------------------------------------------------------------------------------------------

    /// Is called before every change to colours, effects and brightness; `done` ends it. A drag is one change from its
    /// start to its end.
    pub(super) fn remember(&mut self, done: bool) {
        if !self.changes.dragging
            && let Ok(engine) = self.core.state.engine()
        {
            if self.changes.before.len() == UNDO {
                self.changes.before.remove(0);
            }
            self.changes.before.push(engine.snapshot());
        }
        self.changes.dragging = !done;
    }

    /// Forgets the changes: they belong to another profile or to other devices.
    pub(super) fn forget_changes(&mut self) {
        self.changes.before.clear();
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.changes.before.is_empty() && !self.changes.undoing
    }

    /// Takes the last change back.
    pub(super) fn undo(&mut self) {
        if !self.can_undo() {
            return;
        }
        let Some(before) = self.changes.before.pop() else {
            return;
        };
        (self.error, self.notice, self.changes.undoing) = (None, None, true);
        for line in self.changes.lines.values_mut() {
            line.waiting = None;
        }
        self.core.job(
            "cc-undo",
            move |core| commands::restore(&core.state, &before),
            |app, done| {
                app.changes.undoing = false;
                app.error = done.err();
                app.read_devices();
            },
        );
    }
}
