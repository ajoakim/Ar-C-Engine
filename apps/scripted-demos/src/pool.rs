//! The pool game as a script sees it (ADR-0090). The window owns the `PlaySession`, so the host
//! never touches it: before a script call `PoolScripting` copies what the script may read into a
//! `Snapshot` (a clone of the game), the script's changes are queued as `PoolCmd`s, and after the
//! call returned `Ok` they are applied to the session. The rules are the script's:
//! `on_shot_end(report)` runs when a shot comes to rest, and with `autoplay` on, `on_ready()` runs
//! while the cue is idle, so the script can aim, set the power and shoot.

use physics_demo::cue::Phase;
use physics_demo::play::PlaySession;
use physics_demo::pool::{BALL_RADIUS, PoolGame};
use script_core::{
    Host, HostFn, Limits, Reload, Script, ScriptError, ScriptWatcher, SharedHost, Value,
};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

pub const POOL_FNS: &[HostFn] = &[
    HostFn {
        name: "ball_count",
        arity: 0,
    },
    HostFn {
        name: "ball_number",
        arity: 1,
    },
    HostFn {
        name: "ball_pos",
        arity: 1,
    },
    HostFn {
        name: "ball_pocketed",
        arity: 1,
    },
    HostFn {
        name: "cue_pos",
        arity: 0,
    },
    HostFn {
        name: "table_half",
        arity: 0,
    },
    HostFn {
        name: "pocket_pos",
        arity: 1,
    },
    HostFn {
        name: "ball_radius",
        arity: 0,
    },
    HostFn {
        name: "placeable",
        arity: 2,
    },
    HostFn {
        name: "phase",
        arity: 0,
    },
    HostFn {
        name: "shots",
        arity: 0,
    },
    HostFn {
        name: "aim_at",
        arity: 2,
    },
    HostFn {
        name: "set_power",
        arity: 1,
    },
    HostFn {
        name: "set_offset",
        arity: 2,
    },
    HostFn {
        name: "shoot",
        arity: 0,
    },
    HostFn {
        name: "place_cue",
        arity: 2,
    },
    HostFn {
        name: "ball_in_hand",
        arity: 0,
    },
    HostFn {
        name: "rack",
        arity: 1,
    },
    HostFn {
        name: "status",
        arity: 1,
    },
    HostFn {
        name: "autoplay",
        arity: 1,
    },
];

/// A change the script asked for, applied to the session after its call returned `Ok`.
#[derive(Debug, Clone, PartialEq)]
pub enum PoolCmd {
    AimAt(f64, f64),
    Power(f64),
    Offset(f64, f64),
    Shoot,
    Place(f64, f64),
    BallInHand,
    Rack(u64),
    Status(String),
    Autoplay(bool),
}

/// What happened in the shot that just came to rest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Numbers of the balls pocketed by it, in the order of the rack list.
    pub pocketed: Vec<u8>,
    pub cue_pocketed: bool,
    /// Number of the first ball the cue ball touched, `None` when it touched none.
    pub first_hit: Option<u8>,
    /// Shots played so far including this one.
    pub shot: usize,
}

impl Report {
    fn to_value(&self) -> Value {
        Value::map([
            (
                "pocketed",
                Value::Array(
                    self.pocketed
                        .iter()
                        .map(|n| Value::Int(i64::from(*n)))
                        .collect(),
                ),
            ),
            ("cue_pocketed", Value::Bool(self.cue_pocketed)),
            (
                "first_hit",
                Value::Int(self.first_hit.map_or(-1, i64::from)),
            ),
            ("shot", Value::Int(self.shot as i64)),
        ])
    }
}

struct Snapshot {
    game: PoolGame,
    cue_ball: usize,
    phase: Phase,
    shots: usize,
}

pub struct PoolHost {
    snap: Option<Snapshot>,
    pending: Vec<PoolCmd>,
    applied: Vec<PoolCmd>,
}

fn pair(x: f64, z: f64) -> Value {
    Value::Array(vec![Value::Float(x), Value::Float(z)])
}

fn num(a: &[Value], i: usize) -> Result<f64, String> {
    a.get(i)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("argument {} must be a finite number", i + 1))
}

impl PoolHost {
    fn snap(&self) -> Result<&Snapshot, String> {
        self.snap
            .as_ref()
            .ok_or_else(|| "no game attached".to_owned())
    }

    fn ball(&self, a: &[Value]) -> Result<usize, String> {
        let i = a
            .first()
            .and_then(Value::as_i64)
            .ok_or("argument 1 must be a ball index")?;
        usize::try_from(i)
            .ok()
            .filter(|i| *i < self.snap().map_or(0, |s| s.game.balls.len()))
            .ok_or_else(|| format!("no ball {i}"))
    }
}

impl Host for PoolHost {
    fn call(&mut self, name: &str, a: Vec<Value>) -> Result<Value, String> {
        match name {
            "ball_count" => Ok(Value::Int(self.snap()?.game.balls.len() as i64)),
            "ball_number" => {
                let i = self.ball(&a)?;
                Ok(Value::Int(i64::from(self.snap()?.game.balls[i].0)))
            }
            "ball_pos" => {
                let i = self.ball(&a)?;
                let g = &self.snap()?.game;
                let p = g.world.bodies()[g.balls[i].1.0 as usize].position;
                Ok(pair(p.x, p.z))
            }
            "ball_pocketed" => {
                let i = self.ball(&a)?;
                Ok(Value::Bool(self.snap()?.game.pocketed[i].is_some()))
            }
            "cue_pos" => {
                let s = self.snap()?;
                let p = s.game.world.bodies()[s.game.balls[s.cue_ball].1.0 as usize].position;
                Ok(pair(p.x, p.z))
            }
            "table_half" => {
                let t = &self.snap()?.game.table;
                Ok(pair(t.half_length, t.half_width))
            }
            "pocket_pos" => {
                let k = a
                    .first()
                    .and_then(Value::as_i64)
                    .ok_or("argument 1 must be a pocket")?;
                let p = self.snap()?.game.table.pockets();
                usize::try_from(k)
                    .ok()
                    .and_then(|k| p.get(k))
                    .map(|p| pair(p.center.0, p.center.1))
                    .ok_or_else(|| format!("no pocket {k}"))
            }
            "ball_radius" => Ok(Value::Float(BALL_RADIUS)),
            "placeable" => {
                let (x, z) = (num(&a, 0)?, num(&a, 1)?);
                let s = self.snap()?;
                Ok(Value::Bool(s.game.placeable(x, z, s.cue_ball)))
            }
            "phase" => Ok(Value::Str(
                match self.snap()?.phase {
                    Phase::Aiming => "aiming",
                    Phase::Rolling => "rolling",
                    Phase::InHand => "in_hand",
                }
                .to_owned(),
            )),
            "shots" => Ok(Value::Int(self.snap()?.shots as i64)),
            "aim_at" => {
                let (x, z) = (num(&a, 0)?, num(&a, 1)?);
                let s = self.snap()?;
                let p = s.game.world.bodies()[s.game.balls[s.cue_ball].1.0 as usize].position;
                if (x - p.x) * (x - p.x) + (z - p.z) * (z - p.z) < 1e-6 {
                    return Err("the aim point is on the cue ball".into());
                }
                self.pending.push(PoolCmd::AimAt(x, z));
                Ok(Value::Unit)
            }
            "set_power" => {
                let p = num(&a, 0)?;
                if !(0.0..=1.0).contains(&p) {
                    return Err("power is between 0 and 1".into());
                }
                self.pending.push(PoolCmd::Power(p));
                Ok(Value::Unit)
            }
            "set_offset" => {
                self.pending.push(PoolCmd::Offset(num(&a, 0)?, num(&a, 1)?));
                Ok(Value::Unit)
            }
            "shoot" => {
                if self.snap()?.phase != Phase::Aiming {
                    return Err("the cue can only shoot while aiming".into());
                }
                self.pending.push(PoolCmd::Shoot);
                Ok(Value::Unit)
            }
            "place_cue" => {
                let (x, z) = (num(&a, 0)?, num(&a, 1)?);
                let s = self.snap()?;
                if s.phase != Phase::InHand {
                    return Err("the cue ball is not in hand".into());
                }
                if !s.game.placeable(x, z, s.cue_ball) {
                    return Err(format!("the cue ball cannot rest at ({x:.3}, {z:.3})"));
                }
                self.pending.push(PoolCmd::Place(x, z));
                Ok(Value::Unit)
            }
            "ball_in_hand" => {
                if self.snap()?.phase != Phase::Aiming {
                    return Err("ball in hand is given while aiming".into());
                }
                self.pending.push(PoolCmd::BallInHand);
                Ok(Value::Unit)
            }
            "rack" => {
                let seed = a
                    .first()
                    .and_then(Value::as_i64)
                    .ok_or("argument 1 must be a seed")?;
                self.pending.push(PoolCmd::Rack(seed as u64));
                Ok(Value::Unit)
            }
            "status" => {
                let t = a
                    .first()
                    .and_then(Value::as_str)
                    .ok_or("argument 1 must be text")?;
                self.pending
                    .push(PoolCmd::Status(t.chars().take(120).collect()));
                Ok(Value::Unit)
            }
            "autoplay" => {
                let on = a
                    .first()
                    .and_then(Value::as_bool)
                    .ok_or("argument 1 must be a bool")?;
                self.pending.push(PoolCmd::Autoplay(on));
                Ok(Value::Unit)
            }
            _ => Err(format!("no host function `{name}`")),
        }
    }

    fn commit(&mut self) -> Result<(), String> {
        self.applied.append(&mut self.pending);
        Ok(())
    }

    fn rollback(&mut self) {
        self.pending.clear();
    }
}

/// A script that owns the rules of a played pool session.
pub struct PoolScripting {
    host: Rc<RefCell<PoolHost>>,
    watcher: ScriptWatcher,
    file: String,
    /// Shots whose end has been reported to the script.
    reported: usize,
    /// Which balls were pocketed when the last shot was reported (or at the start).
    before: Vec<bool>,
    attached: bool,
    pub autoplay: bool,
    /// The last `status(text)` the script set.
    pub status: String,
    /// The error of the last failed script call, until a reload succeeds.
    pub last_error: Option<ScriptError>,
    pub errors: u32,
    /// Placements and strikes the session refused after the script had asked (never silent).
    pub refused: Vec<String>,
    /// `print` output of the script.
    pub log: Vec<String>,
}

impl PoolScripting {
    /// Load the script; `poll_every` is the number of `drive` calls between looks at the file.
    ///
    /// # Errors
    /// The file does not read or compile.
    pub fn open(path: &Path, poll_every: u32) -> Result<Self, ScriptError> {
        let host = Rc::new(RefCell::new(PoolHost {
            snap: None,
            pending: Vec::new(),
            applied: Vec::new(),
        }));
        let shared: SharedHost = host.clone();
        let watcher = ScriptWatcher::open(path, poll_every, Limits::default(), POOL_FNS, shared)?;
        let file = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        Ok(Self {
            host,
            watcher,
            file,
            reported: 0,
            before: Vec::new(),
            attached: false,
            autoplay: false,
            status: String::new(),
            last_error: None,
            errors: 0,
            refused: Vec::new(),
            log: Vec::new(),
        })
    }

    pub fn script(&mut self) -> &mut Script {
        self.watcher.script()
    }

    fn snapshot(&self, s: &PlaySession) -> Snapshot {
        Snapshot {
            game: s.game.clone(),
            cue_ball: s.cue.ball,
            phase: s.phase(),
            shots: s.shots().len(),
        }
    }

    fn report(&self, s: &PlaySession) -> Report {
        let pocketed = s
            .game
            .balls
            .iter()
            .zip(&s.game.pocketed)
            .enumerate()
            .filter(|(i, (_, p))| p.is_some() && !self.before.get(*i).copied().unwrap_or(false))
            .map(|(_, (b, _))| b.0)
            .collect();
        Report {
            pocketed,
            cue_pocketed: s.game.pocketed[s.cue.ball].is_some(),
            first_hit: s.first_hit().map(|i| s.game.balls[i].0),
            shot: s.shots().len(),
        }
    }

    /// Call a script function (if defined) and apply what it asked for to `session`.
    fn call(&mut self, session: &mut PlaySession, name: &str, args: &[Value]) {
        if !self.watcher.script().has_fn(name, args.len()) {
            return;
        }
        self.host.borrow_mut().snap = Some(self.snapshot(session));
        if let Err(e) = self.watcher.script().call(name, args) {
            self.errors += 1;
            self.last_error = Some(e);
        }
        let mut l = self.watcher.script().take_log();
        self.log.append(&mut l);
        let cmds = std::mem::take(&mut self.host.borrow_mut().applied);
        for c in cmds {
            self.apply(session, c);
        }
    }

    fn apply(&mut self, s: &mut PlaySession, c: PoolCmd) {
        match c {
            PoolCmd::AimAt(x, z) => {
                s.cue.aim_at(s.cue_position(), (x, z));
            }
            PoolCmd::Power(p) => s.cue.power = p,
            PoolCmd::Offset(x, y) => {
                s.cue.offset = (0.0, 0.0);
                s.cue.move_offset(x, y);
            }
            PoolCmd::Shoot => {
                if let Err(e) = s.fire() {
                    self.refused.push(format!("shot refused: {e}"));
                }
            }
            PoolCmd::Place(x, z) => {
                if !s.move_hand(x, z) {
                    self.refused
                        .push(format!("placement at ({x:.3}, {z:.3}) refused"));
                } else if let Err(e) = s.fire() {
                    self.refused.push(format!("placement refused: {e}"));
                }
            }
            PoolCmd::BallInHand => s.give_ball_in_hand(),
            PoolCmd::Rack(seed) => {
                if let Err(e) = s.reseed(seed) {
                    self.refused.push(format!("rack refused: {e}"));
                }
                self.reported = 0;
                self.before = vec![false; s.game.pocketed.len()];
            }
            PoolCmd::Status(t) => self.status = t,
            PoolCmd::Autoplay(on) => self.autoplay = on,
        }
    }

    /// Hand the rules of `session` to the script and run its `on_init`.
    pub fn attach(&mut self, session: &mut PlaySession) {
        session.set_external_rules(true);
        self.before = session.game.pocketed.iter().map(Option::is_some).collect();
        self.reported = session.shots().len();
        self.attached = true;
        self.call(session, "on_init", &[]);
    }

    /// Once per frame, after the session has been ticked: look for an edited script, report a
    /// shot that came to rest, and let the script play while the cue is idle (`autoplay`).
    pub fn drive(&mut self, session: &mut PlaySession) {
        if !self.attached {
            self.attach(session);
        }
        match self.watcher.poll() {
            Reload::Reloaded => {
                self.last_error = None;
                self.call(session, "on_reload", &[]);
            }
            Reload::Failed(e) => self.last_error = Some(e),
            Reload::Unchanged => {}
        }
        // A session that started again (Enter in the window) has fewer shots than reported.
        if session.shots().len() < self.reported {
            self.reported = session.shots().len();
            self.before = session.game.pocketed.iter().map(Option::is_some).collect();
        }
        if session.phase() != Phase::Rolling && session.shots().len() > self.reported {
            self.reported = session.shots().len();
            let r = self.report(session);
            self.before = session.game.pocketed.iter().map(Option::is_some).collect();
            self.call(session, "on_shot_end", &[r.to_value()]);
        }
        if self.autoplay && session.phase() != Phase::Rolling {
            self.call(session, "on_ready", &[]);
        }
    }

    /// A one-line state for the window title.
    pub fn title(&self) -> String {
        let mut t = format!("script: {}", self.file);
        if !self.status.is_empty() {
            t.push_str(" | ");
            t.push_str(&self.status);
        }
        if let Some(e) = &self.last_error {
            t.push_str(&format!(" | SCRIPT ERROR: {e}"));
        }
        t
    }
}
