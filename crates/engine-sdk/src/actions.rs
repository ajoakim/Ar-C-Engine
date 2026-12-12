//! Named actions and axes over engine input events (ADR-0053).
//!
//! An [`ActionMap`] holds contexts of named actions. Each action has chords (bindings that must
//! all be down), axis sources (two keys, or a gamepad axis fed as a plain value), and a dead
//! zone. The map consumes [`InputEvent`]s and [`PadEvent`]s and answers `held`, `pressed`,
//! `released` and `value` queries. Edges are latched at event time and cleared by
//! [`ActionMap::end_frame`], so a tap shorter than a frame is still seen.

use std::collections::{BTreeMap, HashMap, HashSet};

use engine_platform::{InputEvent, KeyCode, MouseButton};
use serde::{Deserialize, Serialize};

/// Gamepad button as a plain value (no device backend yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadButton {
    South,
    East,
    West,
    North,
    LeftBumper,
    RightBumper,
    Start,
    Select,
    DPadUp,
    DPadDown,
    DPadLeft,
    DPadRight,
}

/// Gamepad axis as a plain value in `[-1, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

/// Gamepad input fed by the application; the SDK has no device backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PadEvent {
    Button { button: PadButton, pressed: bool },
    Axis { axis: PadAxis, value: f32 },
}

/// One physical input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Binding {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(PadButton),
}

/// Bindings that must all be down for the chord to count.
pub type Chord = Vec<Binding>;

/// Analog contribution to an action.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AxisSource {
    /// -1 while `neg` is down, +1 while `pos` is down (0 when both).
    Keys { neg: Binding, pos: Binding },
    /// Gamepad axis times `scale` (use a negative scale to invert), after the dead zone.
    Pad { axis: PadAxis, scale: f32 },
}

/// One named action: a button (chords), an axis (sources) or both.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ActionDef {
    /// Any chord fully down gives value 1.
    pub chords: Vec<Chord>,
    /// Summed with the chord value, then clamped to `[-1, 1]`.
    pub axes: Vec<AxisSource>,
    /// Gamepad axis dead zone in `[0, 1)`: below it 0, above it rescaled so the edge is continuous.
    pub dead_zone: f32,
}

impl ActionDef {
    /// Button action: any one of `bindings` triggers it.
    pub fn buttons(bindings: impl IntoIterator<Item = Binding>) -> Self {
        Self {
            chords: bindings.into_iter().map(|b| vec![b]).collect(),
            ..Self::default()
        }
    }

    /// Axis action from the given sources.
    pub fn axis(axes: impl IntoIterator<Item = AxisSource>) -> Self {
        Self {
            axes: axes.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Sets the dead zone.
    #[must_use]
    pub fn with_dead_zone(mut self, dead_zone: f32) -> Self {
        self.dead_zone = dead_zone;
        self
    }

    fn validate(&self, name: &str) -> Result<(), ActionError> {
        if name.is_empty() {
            return Err(ActionError::Invalid("empty action name".into()));
        }
        if self.chords.iter().any(Vec::is_empty) {
            return Err(ActionError::Invalid(format!("action {name}: empty chord")));
        }
        if !(self.dead_zone.is_finite() && (0.0..1.0).contains(&self.dead_zone)) {
            return Err(ActionError::Invalid(format!(
                "action {name}: dead zone {} outside [0, 1)",
                self.dead_zone
            )));
        }
        let bad_scale = self
            .axes
            .iter()
            .any(|a| matches!(a, AxisSource::Pad { scale, .. } if !scale.is_finite()));
        if bad_scale {
            return Err(ActionError::Invalid(format!(
                "action {name}: non-finite axis scale"
            )));
        }
        Ok(())
    }

    fn value(&self, down: &HashSet<Binding>, pad: &HashMap<PadAxis, f32>) -> f32 {
        let mut v = f32::from(u8::from(
            self.chords
                .iter()
                .any(|c| c.iter().all(|b| down.contains(b))),
        ));
        for a in &self.axes {
            v += match *a {
                AxisSource::Keys { neg, pos } => {
                    f32::from(u8::from(down.contains(&pos)))
                        - f32::from(u8::from(down.contains(&neg)))
                }
                AxisSource::Pad { axis, scale } => {
                    let raw = pad.get(&axis).copied().unwrap_or(0.0);
                    let mag = raw.abs();
                    if mag < self.dead_zone {
                        0.0
                    } else {
                        raw.signum() * (mag - self.dead_zone) / (1.0 - self.dead_zone) * scale
                    }
                }
            };
        }
        v.clamp(-1.0, 1.0)
    }
}

fn yes() -> bool {
    true
}

/// A named group of actions that can be switched on and off together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    pub name: String,
    #[serde(default = "yes")]
    pub active: bool,
    pub actions: BTreeMap<String, ActionDef>,
}

/// Errors from building, rebinding or parsing an action map.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ActionError {
    #[error("action map ron: {0}")]
    Parse(String),
    #[error("invalid action map: {0}")]
    Invalid(String),
    #[error("unknown context {0}")]
    UnknownContext(String),
    #[error("unknown action {0}")]
    UnknownAction(String),
}

#[derive(Debug, Clone, Copy, Default)]
struct ActState {
    value: f32,
    pressed: bool,
    released: bool,
}

#[derive(Debug, Clone, Default)]
struct Runtime {
    down: HashSet<Binding>,
    pad: HashMap<PadAxis, f32>,
    state: HashMap<String, ActState>,
}

/// Action and axis map plus the live input state it evaluates.
///
/// An action resolves over all active contexts: chords are ORed, axis values are summed.
/// Queries for unknown or inactive actions return false / 0.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ActionMap {
    contexts: Vec<Context>,
    #[serde(skip)]
    rt: Runtime,
}

/// Largest action-map text `from_ron` accepts (a trust boundary: files are user-editable).
const MAX_RON_BYTES: usize = 1 << 20;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMap {
    contexts: Vec<Context>,
}

// Hand-written so that every deserializer, not only `from_ron`, applies the same validation.
impl<'de> Deserialize<'de> for ActionMap {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::from_raw(RawMap::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

impl ActionMap {
    /// Empty map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Contexts in definition order.
    pub fn contexts(&self) -> &[Context] {
        &self.contexts
    }

    /// Adds or replaces an action, creating an active context if needed.
    pub fn define(
        &mut self,
        context: &str,
        action: &str,
        def: ActionDef,
    ) -> Result<(), ActionError> {
        def.validate(action)?;
        if context.is_empty() {
            return Err(ActionError::Invalid("empty context name".into()));
        }
        let idx = self.contexts.iter().position(|c| c.name == context);
        let ctx = match idx {
            Some(i) => &mut self.contexts[i],
            None => {
                self.contexts.push(Context {
                    name: context.to_owned(),
                    active: true,
                    actions: BTreeMap::new(),
                });
                self.contexts.last_mut().expect("just pushed")
            }
        };
        ctx.actions.insert(action.to_owned(), def);
        self.refresh();
        Ok(())
    }

    fn def_mut(&mut self, context: &str, action: &str) -> Result<&mut ActionDef, ActionError> {
        self.contexts
            .iter_mut()
            .find(|c| c.name == context)
            .ok_or_else(|| ActionError::UnknownContext(context.to_owned()))?
            .actions
            .get_mut(action)
            .ok_or_else(|| ActionError::UnknownAction(action.to_owned()))
    }

    /// Replaces the chords of an existing action (axes and dead zone stay).
    pub fn rebind(
        &mut self,
        context: &str,
        action: &str,
        chords: Vec<Chord>,
    ) -> Result<(), ActionError> {
        let def = self.def_mut(context, action)?;
        let old = std::mem::replace(&mut def.chords, chords);
        if let Err(e) = def.validate(action) {
            def.chords = old;
            return Err(e);
        }
        self.refresh();
        Ok(())
    }

    /// Replaces the axis sources of an existing action.
    pub fn set_axes(
        &mut self,
        context: &str,
        action: &str,
        axes: Vec<AxisSource>,
    ) -> Result<(), ActionError> {
        let def = self.def_mut(context, action)?;
        let old = std::mem::replace(&mut def.axes, axes);
        if let Err(e) = def.validate(action) {
            def.axes = old;
            return Err(e);
        }
        self.refresh();
        Ok(())
    }

    /// Switches a context on or off.
    pub fn set_context(&mut self, context: &str, active: bool) -> Result<(), ActionError> {
        self.contexts
            .iter_mut()
            .find(|c| c.name == context)
            .ok_or_else(|| ActionError::UnknownContext(context.to_owned()))?
            .active = active;
        self.refresh();
        Ok(())
    }

    /// Parses and validates a map from ron.
    pub fn from_ron(text: &str) -> Result<Self, ActionError> {
        if text.len() > MAX_RON_BYTES {
            return Err(ActionError::Invalid(format!(
                "action map file is {} bytes, cap is {MAX_RON_BYTES}",
                text.len()
            )));
        }
        let raw: RawMap = ron::from_str(text).map_err(|e| ActionError::Parse(e.to_string()))?;
        Self::from_raw(raw)
    }

    fn from_raw(raw: RawMap) -> Result<Self, ActionError> {
        let mut seen = HashSet::new();
        for c in &raw.contexts {
            if c.name.is_empty() || !seen.insert(c.name.as_str()) {
                return Err(ActionError::Invalid(format!(
                    "empty or duplicate context name {:?}",
                    c.name
                )));
            }
            for (n, d) in &c.actions {
                d.validate(n)?;
            }
        }
        Ok(Self {
            contexts: raw.contexts,
            rt: Runtime::default(),
        })
    }

    /// Serialises the definitions (not the live input state).
    pub fn to_ron(&self) -> Result<String, ActionError> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| ActionError::Parse(e.to_string()))
    }

    /// Feeds one engine input event. Cursor, wheel, resize and close events are ignored.
    pub fn handle_input(&mut self, event: &InputEvent) {
        let changed = match *event {
            // Repeats never change state (a repeat after focus loss must not revive a key).
            InputEvent::KeyPressed { repeat: true, .. } => false,
            InputEvent::KeyPressed { key, .. } => self.rt.down.insert(Binding::Key(key)),
            InputEvent::KeyReleased { key } => self.rt.down.remove(&Binding::Key(key)),
            InputEvent::MouseButtonPressed(b) => self.rt.down.insert(Binding::Mouse(b)),
            InputEvent::MouseButtonReleased(b) => self.rt.down.remove(&Binding::Mouse(b)),
            InputEvent::Focused(false) => {
                let any = !self.rt.down.is_empty() || !self.rt.pad.is_empty();
                self.rt.down.clear();
                self.rt.pad.clear();
                any
            }
            _ => false,
        };
        if changed {
            self.refresh();
        }
    }

    /// Feeds one gamepad value. Non-finite axis values are ignored; others clamp to `[-1, 1]`.
    pub fn handle_pad(&mut self, event: PadEvent) {
        match event {
            PadEvent::Button { button, pressed } => {
                let b = Binding::Pad(button);
                if pressed {
                    self.rt.down.insert(b);
                } else {
                    self.rt.down.remove(&b);
                }
            }
            PadEvent::Axis { axis, value } => {
                if !value.is_finite() {
                    return;
                }
                self.rt.pad.insert(axis, value.clamp(-1.0, 1.0));
            }
        }
        self.refresh();
    }

    /// Clears the latched pressed and released edges; call once per frame after reading.
    pub fn end_frame(&mut self) {
        for s in self.rt.state.values_mut() {
            s.pressed = false;
            s.released = false;
        }
    }

    /// Current value in `[-1, 1]`.
    pub fn value(&self, action: &str) -> f32 {
        self.rt.state.get(action).map_or(0.0, |s| s.value)
    }

    /// True while the value is non-zero.
    pub fn held(&self, action: &str) -> bool {
        self.value(action) != 0.0
    }

    /// True if the action became held since the last `end_frame`.
    pub fn pressed(&self, action: &str) -> bool {
        self.rt.state.get(action).is_some_and(|s| s.pressed)
    }

    /// True if the action stopped being held since the last `end_frame`.
    pub fn released(&self, action: &str) -> bool {
        self.rt.state.get(action).is_some_and(|s| s.released)
    }

    fn refresh(&mut self) {
        let Self { contexts, rt } = self;
        let mut next: HashMap<&str, f32> = HashMap::new();
        for c in contexts.iter().filter(|c| c.active) {
            for (name, def) in &c.actions {
                *next.entry(name.as_str()).or_insert(0.0) += def.value(&rt.down, &rt.pad);
            }
        }
        for (name, st) in &mut rt.state {
            apply(st, next.remove(name.as_str()).unwrap_or(0.0));
        }
        for (name, v) in next {
            let mut st = ActState::default();
            apply(&mut st, v);
            rt.state.insert(name.to_owned(), st);
        }
    }
}

fn apply(st: &mut ActState, v: f32) {
    let v = v.clamp(-1.0, 1.0);
    let (was, now) = (st.value != 0.0, v != 0.0);
    st.pressed |= now && !was;
    st.released |= was && !now;
    st.value = v;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: KeyCode) -> Binding {
        Binding::Key(k)
    }
    fn down(k: KeyCode) -> InputEvent {
        InputEvent::KeyPressed {
            key: k,
            repeat: false,
        }
    }
    fn up(k: KeyCode) -> InputEvent {
        InputEvent::KeyReleased { key: k }
    }
    fn map() -> ActionMap {
        let mut m = ActionMap::new();
        m.define("play", "jump", ActionDef::buttons([key(KeyCode::Space)]))
            .unwrap();
        m.define(
            "play",
            "save",
            ActionDef {
                chords: vec![vec![key(KeyCode::ControlLeft), key(KeyCode::S)]],
                ..ActionDef::default()
            },
        )
        .unwrap();
        m.define(
            "play",
            "move_x",
            ActionDef::axis([
                AxisSource::Keys {
                    neg: key(KeyCode::A),
                    pos: key(KeyCode::D),
                },
                AxisSource::Pad {
                    axis: PadAxis::LeftX,
                    scale: 1.0,
                },
            ])
            .with_dead_zone(0.2),
        )
        .unwrap();
        m
    }

    #[test]
    fn edges_across_frames() {
        let mut m = map();
        m.handle_input(&down(KeyCode::Space));
        assert!(m.held("jump") && m.pressed("jump") && !m.released("jump"));
        m.end_frame();
        assert!(m.held("jump") && !m.pressed("jump"));
        m.handle_input(&InputEvent::KeyPressed {
            key: KeyCode::Space,
            repeat: true,
        });
        assert!(!m.pressed("jump"), "repeat is not a new press");
        m.handle_input(&up(KeyCode::Space));
        assert!(!m.held("jump") && m.released("jump"));
        m.end_frame();
        assert!(!m.released("jump"));
    }

    #[test]
    fn tap_within_one_frame_keeps_both_edges() {
        let mut m = map();
        m.handle_input(&down(KeyCode::Space));
        m.handle_input(&up(KeyCode::Space));
        assert!(!m.held("jump") && m.pressed("jump") && m.released("jump"));
    }

    #[test]
    fn chord_needs_all_bindings() {
        let mut m = map();
        m.handle_input(&down(KeyCode::S));
        assert!(!m.held("save"));
        m.handle_input(&down(KeyCode::ControlLeft));
        assert!(m.held("save") && m.pressed("save"));
        m.handle_input(&up(KeyCode::S));
        assert!(!m.held("save"));
    }

    #[test]
    fn keys_axis_and_unknown_action() {
        let mut m = map();
        m.handle_input(&down(KeyCode::D));
        assert_eq!(m.value("move_x"), 1.0);
        m.handle_input(&down(KeyCode::A));
        assert_eq!(m.value("move_x"), 0.0);
        m.handle_input(&up(KeyCode::D));
        assert_eq!(m.value("move_x"), -1.0);
        assert!(!m.held("nope") && m.value("nope") == 0.0 && !m.pressed("nope"));
    }

    #[test]
    fn dead_zone_below_at_above() {
        let mut m = map();
        let axis = |m: &mut ActionMap, v: f32| {
            m.handle_pad(PadEvent::Axis {
                axis: PadAxis::LeftX,
                value: v,
            });
            m.value("move_x")
        };
        assert_eq!(axis(&mut m, 0.19), 0.0);
        assert_eq!(axis(&mut m, 0.2), 0.0);
        assert!((axis(&mut m, 0.6) - 0.5).abs() < 1e-6);
        assert!((axis(&mut m, -1.0) + 1.0).abs() < 1e-6);
        assert_eq!(axis(&mut m, f32::NAN), -1.0, "non-finite ignored");
        assert_eq!(axis(&mut m, 5.0), 1.0, "clamped");
    }

    #[test]
    fn pad_button_and_inactive_context() {
        let mut m = map();
        m.rebind("play", "jump", vec![vec![Binding::Pad(PadButton::South)]])
            .unwrap();
        m.handle_pad(PadEvent::Button {
            button: PadButton::South,
            pressed: true,
        });
        assert!(m.pressed("jump"));
        m.set_context("play", false).unwrap();
        assert!(!m.held("jump") && m.released("jump"));
        m.set_context("play", true).unwrap();
        assert!(m.held("jump"), "state follows the still-down binding");
    }

    #[test]
    fn focus_loss_releases_everything() {
        let mut m = map();
        m.handle_input(&down(KeyCode::Space));
        m.handle_input(&InputEvent::Focused(false));
        assert!(!m.held("jump") && m.released("jump"));
    }

    #[test]
    fn rebind_moves_the_key() {
        let mut m = map();
        m.rebind("play", "jump", vec![vec![key(KeyCode::Enter)]])
            .unwrap();
        m.handle_input(&down(KeyCode::Space));
        assert!(!m.held("jump"));
        m.handle_input(&down(KeyCode::Enter));
        assert!(m.held("jump"));
    }

    #[test]
    fn rebind_errors_leave_map_unchanged() {
        let mut m = map();
        assert_eq!(
            m.rebind("nope", "jump", vec![]),
            Err(ActionError::UnknownContext("nope".into()))
        );
        assert_eq!(
            m.rebind("play", "nope", vec![]),
            Err(ActionError::UnknownAction("nope".into()))
        );
        assert!(matches!(
            m.rebind("play", "jump", vec![vec![]]),
            Err(ActionError::Invalid(_))
        ));
        m.handle_input(&down(KeyCode::Space));
        assert!(m.held("jump"), "old binding still works");
    }

    #[test]
    fn ron_round_trip_and_typed_errors() {
        let m = map();
        let text = m.to_ron().unwrap();
        let back = ActionMap::from_ron(&text).unwrap();
        assert_eq!(back.contexts(), m.contexts());
        assert!(matches!(
            ActionMap::from_ron("(contexts: oops"),
            Err(ActionError::Parse(_))
        ));
        assert!(matches!(
            ActionMap::from_ron("(contexts: [], extra: 1)"),
            Err(ActionError::Parse(_))
        ));
        let bad_zone = r#"(contexts: [(name: "a", actions: {"x": (dead_zone: 1.5)})])"#;
        assert!(matches!(
            ActionMap::from_ron(bad_zone),
            Err(ActionError::Invalid(_))
        ));
        let empty_chord = r#"(contexts: [(name: "a", actions: {"x": (chords: [[]])})])"#;
        assert!(matches!(
            ActionMap::from_ron(empty_chord),
            Err(ActionError::Invalid(_))
        ));
        // The Deserialize impl validates too (a NaN dead zone must not slip past it).
        let nan = r#"(contexts: [(name: "a", actions: {"x": (dead_zone: NaN)})])"#;
        assert!(ron::from_str::<ActionMap>(nan).is_err());
        let huge = " ".repeat(MAX_RON_BYTES + 1);
        assert!(matches!(
            ActionMap::from_ron(&huge),
            Err(ActionError::Invalid(_))
        ));
        let dup = r#"(contexts: [(name: "a", actions: {}), (name: "a", actions: {})])"#;
        assert!(matches!(
            ActionMap::from_ron(dup),
            Err(ActionError::Invalid(_))
        ));
    }
}
