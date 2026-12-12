//! Fly camera controller driven by SDK input events.

use engine_sdk::{
    ActionDef, ActionMap, AxisSource, Binding, Camera, DVec3, InputEvent, KeyCode, MouseButton,
    Quat, SdkError, Vec3,
};

/// Context of [`default_fly_actions`].
pub const FLY_CONTEXT: &str = "fly";

/// Default fly bindings (ADR-0053): axes `move_forward`, `move_right`, `move_up` and button
/// `boost`.
pub fn default_fly_actions() -> ActionMap {
    let axis = |pairs: [(KeyCode, KeyCode); 2]| {
        ActionDef::axis(pairs.map(|(neg, pos)| AxisSource::Keys {
            neg: Binding::Key(neg),
            pos: Binding::Key(pos),
        }))
    };
    let mut m = ActionMap::new();
    let defs = [
        (
            "move_forward",
            axis([(KeyCode::S, KeyCode::W), (KeyCode::Down, KeyCode::Up)]),
        ),
        (
            "move_right",
            axis([(KeyCode::A, KeyCode::D), (KeyCode::Left, KeyCode::Right)]),
        ),
        (
            "move_up",
            axis([
                (KeyCode::Q, KeyCode::E),
                (KeyCode::ControlLeft, KeyCode::Space),
            ]),
        ),
        (
            "boost",
            ActionDef::buttons([Binding::Key(KeyCode::ShiftLeft)]),
        ),
    ];
    for (name, def) in defs {
        m.define(FLY_CONTEXT, name, def)
            .expect("default fly actions are valid");
    }
    m
}

/// Free-fly camera: WASD/arrows move, E/Space up, Q/Ctrl down, Shift boosts,
/// right-mouse-drag looks.
#[derive(Debug, Clone)]
pub struct FlyCamera {
    /// Yaw in radians (about +Y).
    pub yaw: f32,
    /// Pitch in radians, clamped to +-[`Self::MAX_PITCH`].
    pub pitch: f32,
    /// Base speed in metres per second.
    pub speed: f64,
    /// Speed multiplier while boosting.
    pub boost: f64,
    /// Look sensitivity in radians per pixel.
    pub sensitivity: f32,
    actions: ActionMap,
    looking: bool,
    last_cursor: Option<(f64, f64)>,
}

impl Default for FlyCamera {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            speed: 5.0,
            boost: 10.0,
            sensitivity: 0.003,
            actions: default_fly_actions(),
            looking: false,
            last_cursor: None,
        }
    }
}

impl FlyCamera {
    /// 89 degrees in radians.
    pub const MAX_PITCH: f32 = 1.553_343;

    /// Create a controller with default tuning.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one input event.
    pub fn handle_input(&mut self, event: &InputEvent) {
        self.actions.handle_input(event);
        match event {
            InputEvent::MouseButtonPressed(MouseButton::Right) => {
                self.looking = true;
                self.last_cursor = None;
            }
            InputEvent::MouseButtonReleased(MouseButton::Right) => {
                self.looking = false;
                self.last_cursor = None;
            }
            InputEvent::CursorMoved { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return;
                }
                if self.looking {
                    if let Some((lx, ly)) = self.last_cursor {
                        self.yaw -= (x - lx) as f32 * self.sensitivity;
                        self.pitch = (self.pitch - (y - ly) as f32 * self.sensitivity)
                            .clamp(-Self::MAX_PITCH, Self::MAX_PITCH);
                    }
                    self.last_cursor = Some((*x, *y));
                }
            }
            InputEvent::Focused(false) => {
                self.looking = false;
                self.last_cursor = None;
            }
            _ => {}
        }
    }

    /// The action map driving this controller, for rebinding keys.
    pub fn actions_mut(&mut self) -> &mut ActionMap {
        &mut self.actions
    }

    /// Current look orientation.
    pub fn orientation(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }

    /// Advance the camera by `dt` seconds.
    pub fn update(&mut self, dt: f64, camera: &mut Camera) -> Result<(), SdkError> {
        let orientation = self.orientation();
        camera.orientation = orientation;
        if !(dt.is_finite() && dt > 0.0) {
            return Ok(());
        }
        self.actions.end_frame();
        // Rotate only the horizontal input; vertical input stays world +Y.
        let local = Vec3::new(
            self.actions.value("move_right"),
            0.0,
            -self.actions.value("move_forward"),
        );
        let rotated = orientation * local;
        let dir = rotated + Vec3::new(0.0, self.actions.value("move_up"), 0.0);
        let len = dir.length();
        if len <= 0.0 || !len.is_finite() {
            return Ok(());
        }
        let dir = dir / len;
        let mult = if self.actions.held("boost") {
            self.boost
        } else {
            1.0
        };
        let v: DVec3 = dir.as_dvec3() * self.speed * mult * dt;
        camera.position = camera.position.translated(v)?;
        Ok(())
    }
}
