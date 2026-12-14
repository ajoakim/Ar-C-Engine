use crate::host::{HOST_FNS, SimHost};
use crate::trace::{SceneTrace, TRACE_VERSION};
use engine_sdk::{InputEvent, KeyCode, MouseButton, Timeline};
use script_core::{Limits, Reload, ScriptError, ScriptWatcher, SharedHost, Value};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum SimError {
    #[error(transparent)]
    Script(#[from] ScriptError),
}

/// A script driving a physics world on the engine `Timeline`: each fixed tick calls the script's
/// `on_tick(step)` and then steps the world; `on_init()` runs once first and `on_input(kind,
/// name)` for every input event; `on_reload()` runs after a hot reload. All are optional.
pub struct ScriptedSim {
    pub host: Rc<RefCell<SimHost>>,
    watcher: ScriptWatcher,
    timeline: Timeline,
    hashes: Vec<u64>,
    /// The error of the last script call that failed (the simulation keeps stepping); it stays
    /// until a hot reload succeeds.
    pub last_error: Option<ScriptError>,
    /// The world refused a material update (never for valid input); the run goes on.
    pub material_error: Option<String>,
    /// Script calls that failed so far.
    pub errors: u32,
    /// `print` output of the script.
    pub log: Vec<String>,
}

fn key_name(k: KeyCode) -> String {
    format!("{k:?}")
}

fn button_name(b: MouseButton) -> String {
    format!("Mouse{b:?}")
}

impl ScriptedSim {
    /// Load the script at `path` against `host` and run its `on_init`; `poll_every` is the number
    /// of frames between looks at the file.
    ///
    /// # Errors
    /// The file does not read or compile, or `on_init` fails.
    pub fn open(path: &Path, host: SimHost, poll_every: u32) -> Result<Self, SimError> {
        let timeline = Timeline::new(host.world.timeline_config());
        let host = Rc::new(RefCell::new(host));
        let shared: SharedHost = host.clone();
        let watcher = ScriptWatcher::open(path, poll_every, Limits::default(), HOST_FNS, shared)?;
        let mut sim = Self {
            host,
            watcher,
            timeline,
            hashes: Vec::new(),
            last_error: None,
            material_error: None,
            errors: 0,
            log: Vec::new(),
        };
        if sim.watcher.script().has_fn("on_init", 0) {
            sim.watcher.script().call("on_init", &[])?;
            sim.drain_log();
        }
        Ok(sim)
    }

    fn drain_log(&mut self) {
        let mut l = self.watcher.script().take_log();
        self.log.append(&mut l);
    }

    fn call(&mut self, name: &str, args: &[Value]) {
        if !self.watcher.script().has_fn(name, args.len()) {
            return;
        }
        if let Err(e) = self.watcher.script().call(name, args) {
            self.errors += 1;
            self.last_error = Some(e);
        }
        self.drain_log();
    }

    /// Look at the script file (every `poll_every`th call) and swap in an edit.
    pub fn poll_reload(&mut self) -> Reload {
        let r = self.watcher.poll();
        match &r {
            Reload::Reloaded => {
                self.last_error = None;
                self.call("on_reload", &[]);
            }
            Reload::Failed(e) => self.last_error = Some(e.clone()),
            Reload::Unchanged => {}
        }
        r
    }

    /// One fixed tick: the script, then the world.
    pub fn tick(&mut self) {
        let step = self.host.borrow().world.step_count();
        self.call("on_tick", &[Value::Int(step as i64)]);
        let mut h = self.host.borrow_mut();
        let h = &mut *h;
        h.world.step();
        if let Some(m) = h.materials.as_mut()
            && let Err(e) = m.advance(&mut h.world)
        {
            self.material_error = Some(e.to_string());
        }
        self.hashes.push(h.world.state_hash());
    }

    /// Advance by `dt` real seconds through the timeline; returns the ticks run.
    pub fn frame(&mut self, dt: f64) -> u32 {
        self.poll_reload();
        let ticks = self.timeline.advance(dt).fixed_ticks;
        for _ in 0..ticks {
            self.tick();
        }
        ticks
    }

    /// Deliver an input event: held keys are tracked for `key_held` and `on_input` is called.
    pub fn input(&mut self, ev: &InputEvent) {
        let (kind, name, down) = match *ev {
            InputEvent::KeyPressed { key, repeat: false } => {
                ("key_down", key_name(key), Some(true))
            }
            InputEvent::KeyReleased { key } => ("key_up", key_name(key), Some(false)),
            InputEvent::MouseButtonPressed(b) => ("mouse_down", button_name(b), Some(true)),
            InputEvent::MouseButtonReleased(b) => ("mouse_up", button_name(b), Some(false)),
            _ => return,
        };
        {
            let mut h = self.host.borrow_mut();
            match down {
                Some(true) => h.held.insert(name.clone()),
                _ => h.held.remove(&name),
            };
        }
        self.call("on_input", &[Value::Str(kind.to_owned()), Value::Str(name)]);
    }

    /// The script's own state map (`this`).
    pub fn script_state(&mut self) -> Value {
        self.watcher.script().state()
    }

    pub fn last_operations(&mut self) -> u64 {
        self.watcher.script().last_operations()
    }

    /// State hash after every step so far.
    pub fn hashes(&self) -> &[u64] {
        &self.hashes
    }

    /// The run so far as a trace that replays without the script.
    pub fn trace(&self) -> SceneTrace {
        let h = self.host.borrow();
        SceneTrace {
            version: TRACE_VERSION,
            materials: h.world.materials().clone(),
            surfaces: h.materials.as_ref().map(|m| m.library().clone()),
            commands: h.committed.clone(),
            hashes: self.hashes.clone(),
        }
    }
}
