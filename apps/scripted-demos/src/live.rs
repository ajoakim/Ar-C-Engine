//! The pool window with a script that owns the rules (ADR-0090): `PhysicsLive` plays and draws, a
//! `PoolScripting` is driven once per frame after it, and the title carries the script's status
//! and any script error. Editing the script file while the window runs swaps the new rules in.

use crate::pool::PoolScripting;
use engine_sdk::{App, AppControl, InputEvent, Resources, SceneState, SdkError};
use physics_demo::live::PhysicsLive;

pub struct ScriptedLive {
    inner: PhysicsLive,
    pub script: PoolScripting,
    base_title: String,
    shown: String,
}

impl ScriptedLive {
    /// `inner` must be a played window (`PhysicsLive::play`).
    pub fn new(inner: PhysicsLive, script: PoolScripting) -> Self {
        Self {
            inner,
            script,
            base_title: String::new(),
            shown: String::new(),
        }
    }

    pub fn inner(&self) -> &PhysicsLive {
        &self.inner
    }

    pub fn inner_mut(&mut self) -> &mut PhysicsLive {
        &mut self.inner
    }
}

impl App for ScriptedLive {
    fn setup(&mut self, res: &mut Resources<'_>, scene: &mut SceneState) -> Result<(), SdkError> {
        if let Some(s) = self.inner.session_mut() {
            self.script.attach(s);
        }
        self.inner.setup(res, scene)
    }

    fn input(&mut self, event: &InputEvent, scene: &mut SceneState) {
        self.inner.input(event, scene);
    }

    fn update(&mut self, dt: f64, scene: &mut SceneState) -> AppControl {
        let c = self.inner.update(dt, scene);
        if let Some(s) = self.inner.session_mut() {
            self.script.drive(s);
        }
        // The window sets its title only when it changes; keep the last one and add the script's.
        if let Some(t) = scene.window_title.take() {
            self.base_title = t;
        }
        let title = format!("{} | {}", self.base_title, self.script.title());
        if title != self.shown {
            self.shown.clone_from(&title);
            scene.window_title = Some(title);
        }
        c
    }

    fn gpu_frame(
        &mut self,
        res: &mut Resources<'_>,
        scene: &mut SceneState,
    ) -> Result<(), SdkError> {
        self.inner.gpu_frame(res, scene)
    }
}
