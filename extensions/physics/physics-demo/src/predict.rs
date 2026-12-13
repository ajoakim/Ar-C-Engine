//! Shot prediction (Phase 69, PRD-01..04; ADR-0085): the shot played ahead on a clone of the game.
//!
//! There is no second model: `Predictor` clones the `PoolGame`, strikes the same `Shot` with the
//! same `PoolGame::strike` and steps the clone with the same `PoolGame::step`, so spin, squirt,
//! cushions and every ball that is hit behave exactly as in the real shot. It only watches: after
//! every step it records where the balls it follows are and which pairs touch. The first contact
//! of the struck ball (a ball or a cushion) is the first interaction; after it the struck ball and
//! the ball it hit are followed to their next contact, the second interaction, and then each path
//! stops. Work is done in bounded slices (`advance`) so a window can recompute while the player
//! turns the cue without a hitch; the buffers are reused.

use crate::cue::Contact;
use crate::pool::{BALL_RADIUS, PoolError, PoolGame, Shot, Surface};
use physics_core::DVec3;

/// The longest prediction, in physics steps (15 s at 240 Hz).
pub const MAX_STEPS: u32 = 3600;

/// Steps the window simulates per frame: about 1 to 2 ms at the usual 30 us a step, about 20 ms
/// in the one worst case measured (the break, 500 us a step; `tests/pool_bench.rs`).
pub const SLICE_STEPS: u32 = 40;

/// How a path ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegEnd {
    /// At a contact: index into `Prediction::events`.
    Contact(usize),
    /// The ball went into a pocket.
    Pocketed,
    /// The ball came to rest.
    Rest,
    /// `MAX_STEPS` ran out, or the prediction depth was reached, before the path ended.
    Limit,
}

/// The path of one ball between two interactions, a point on the cloth `(x, z)` per physics step.
#[derive(Debug, Clone, PartialEq)]
pub struct Leg {
    /// Ball index in the game.
    pub ball: usize,
    /// 0: the struck ball before its first interaction; 1: after it, up to the next contact.
    pub stage: u8,
    /// Step (counted from the strike) of `points[0]`; `points[k]` is the ball centre after step
    /// `start_step + k`.
    pub start_step: u32,
    pub points: Vec<(f64, f64)>,
    pub end: LegEnd,
}

/// A contact on a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Event {
    /// Step after which the contact was seen.
    pub step: u32,
    /// The ball that is followed.
    pub ball: usize,
    /// What it touched.
    pub with: Contact,
    /// 1: the first interaction of the shot; 2: the next contact of a path after it.
    pub stage: u8,
    /// The contact point on the cloth `(x, z)`.
    pub point: (f64, f64),
    /// The centre of the followed ball at the touch (the ghost ball at the first interaction), from
    /// the contact geometry; the last point of the leg is where the ball is after that step.
    pub centre: (f64, f64),
}

/// What the prediction found.
#[derive(Debug, Clone, PartialEq)]
pub struct Prediction {
    pub shot: Shot,
    pub depth: u8,
    pub legs: Vec<Leg>,
    pub events: Vec<Event>,
    /// Steps simulated so far.
    pub steps: u32,
    /// No more work to do.
    pub done: bool,
}

type Pair = (u32, u32);

/// A new contact seen from one ball: `(ball, what it touched, contact point, ball centre at touch)`.
type Seen = (usize, Contact, (f64, f64), (f64, f64));

/// Plays a shot ahead in slices.
pub struct Predictor {
    sim: Option<PoolGame>,
    pred: Prediction,
    /// Indices into `pred.legs` that are still followed (and a buffer to build the next list in).
    active: Vec<usize>,
    next_active: Vec<usize>,
    /// Touching pairs after the last step (and a buffer for the new ones).
    prev: Vec<Pair>,
    now: Vec<Pair>,
    found: Vec<Seen>,
    /// Position and velocity `(x, z, vx, vz)` of every ball before the step.
    snap: Vec<(f64, f64, f64, f64)>,
    opened: Vec<usize>,
    spare: Vec<Vec<(f64, f64)>>,
    key: Option<(Shot, u8, u64)>,
}

impl Default for Predictor {
    fn default() -> Self {
        Self::new()
    }
}

impl Predictor {
    pub fn new() -> Self {
        Self {
            sim: None,
            pred: Prediction {
                shot: Shot {
                    ball: 0,
                    aim: (1.0, 0.0),
                    speed: 1.0,
                    offset: (0.0, 0.0),
                    elevation: 0.0,
                    settle_steps: 0,
                    place: None,
                },
                depth: 0,
                legs: Vec::new(),
                events: Vec::new(),
                steps: 0,
                done: true,
            },
            active: Vec::new(),
            next_active: Vec::new(),
            prev: Vec::new(),
            now: Vec::new(),
            found: Vec::new(),
            snap: Vec::new(),
            opened: Vec::new(),
            spare: Vec::new(),
            key: None,
        }
    }

    /// The prediction so far (complete when `done`).
    pub fn prediction(&self) -> &Prediction {
        &self.pred
    }

    /// Begin predicting `shot` from `game` to `depth` interactions (1 or 2; 0 clears). An error
    /// is the physics' own refusal of the strike (the prediction is then empty and done).
    ///
    /// # Errors
    /// The strike is not valid (see `PoolGame::strike`).
    pub fn start(&mut self, game: &PoolGame, shot: &Shot, depth: u8) -> Result<(), PoolError> {
        for leg in self.pred.legs.drain(..) {
            let mut v = leg.points;
            v.clear();
            self.spare.push(v);
        }
        self.pred.events.clear();
        self.active.clear();
        self.prev.clear();
        self.pred.shot = *shot;
        self.pred.depth = depth;
        self.pred.steps = 0;
        self.pred.done = true;
        self.sim = None;
        self.key = Some((*shot, depth, game.world.state_hash()));
        if depth == 0 {
            return Ok(());
        }
        let mut sim = game.clone();
        sim.strike(shot)?;
        let mut points = self.spare.pop().unwrap_or_default();
        points.push(ball_xz(&sim, shot.ball));
        self.pred.legs.push(Leg {
            ball: shot.ball,
            stage: 0,
            start_step: 0,
            points,
            end: LegEnd::Limit,
        });
        self.active.push(0);
        sim.world.set_contact_log(true);
        self.prev
            .extend(sim.world.contacts().iter().map(|c| (c.a.0, c.b.0)));
        self.sim = Some(sim);
        self.pred.done = false;
        Ok(())
    }

    /// Restart when the shot, the depth or the state of the game differ from the last start, then
    /// simulate up to `budget` steps. Returns whether the prediction is complete.
    pub fn update(&mut self, game: &PoolGame, shot: &Shot, depth: u8, budget: u32) -> bool {
        if self.key != Some((*shot, depth, game.world.state_hash()))
            && self.start(game, shot, depth).is_err()
        {
            self.pred.done = true;
        }
        self.advance(budget)
    }

    /// Simulate up to `budget` more steps; true when the prediction is complete.
    pub fn advance(&mut self, budget: u32) -> bool {
        let Some(mut sim) = self.sim.take() else {
            return true;
        };
        for _ in 0..budget {
            if self.pred.done {
                break;
            }
            self.step_once(&mut sim);
        }
        if !self.pred.done {
            self.sim = Some(sim);
        }
        self.pred.done
    }

    fn step_once(&mut self, sim: &mut PoolGame) {
        sim.world.clear_contact_log();
        self.snap.clear();
        self.snap.extend(sim.balls.iter().map(|b| {
            let b = &sim.world.bodies()[b.1.0 as usize];
            (
                b.position.x,
                b.position.z,
                b.linear_velocity.x,
                b.linear_velocity.z,
            )
        }));
        let dt = sim.world.step_seconds();
        sim.step();
        self.pred.steps += 1;
        let n = self.pred.steps;
        for &li in &self.active {
            let at = ball_xz(sim, self.pred.legs[li].ball);
            self.pred.legs[li].points.push(at);
        }
        // Contacts the solver used that were not there in the substep before, seen from each ball.
        // (After the step a collision may be over: balls that meet and part inside one step.)
        self.found.clear();
        let log = sim.world.contact_log();
        let mut next_sub = 0;
        let mut i = 0;
        while i < log.len() {
            let sub = log[i].substep;
            if sub != next_sub {
                self.prev.clear();
            }
            next_sub = sub + 1;
            self.now.clear();
            while i < log.len() && log[i].substep == sub {
                let c = &log[i].contact;
                i += 1;
                let pair = (c.a.0, c.b.0);
                self.now.push(pair);
                if self.prev.contains(&pair) {
                    continue;
                }
                let m = &c.manifold;
                let point = m.points.first().map_or(DVec3::ZERO, |p| p.point);
                let (ia, ib) = (ball_of(sim, c.a.0), ball_of(sim, c.b.0));
                let (snap, dt) = (&self.snap, dt);
                let seen_by =
                    |me: Option<usize>, other: Option<usize>, other_body: u32, sign: f64| {
                        let me = me?;
                        let (with, partner) = match other {
                            Some(j) => (Contact::Ball(j), Some(j)),
                            None if is_obstacle(sim, other_body) => (Contact::Cushion, None),
                            None => return None,
                        };
                        // Normal from what is touched towards this ball.
                        let n = (m.normal.x * sign, m.normal.z * sign);
                        let (centre, at) = touch(snap, me, partner, n, (point.x, point.z), dt);
                        Some((me, with, at, centre))
                    };
                self.found.extend(seen_by(ia, ib, c.b.0, -1.0));
                self.found.extend(seen_by(ib, ia, c.a.0, 1.0));
            }
            std::mem::swap(&mut self.prev, &mut self.now);
        }
        if next_sub != sim.world.last_substeps() {
            self.prev.clear();
        }
        // A followed ball's next contact ends its leg; the first one opens the legs after it.
        let was = std::mem::take(&mut self.active);
        self.next_active.clear();
        self.opened.clear();
        for &li in &was {
            let (ball, stage) = (self.pred.legs[li].ball, self.pred.legs[li].stage);
            // A ball is preferred to a cushion, then the lowest ball index.
            let hit = self
                .found
                .iter()
                .filter(|f| f.0 == ball)
                .min_by_key(|f| (matches!(f.1, Contact::Cushion), ball_index(f.1)))
                .copied();
            if let Some((_, with, point, centre)) = hit {
                self.pred.legs[li].end = LegEnd::Contact(self.pred.events.len());
                self.pred.events.push(Event {
                    step: n,
                    ball,
                    with,
                    stage: stage + 1,
                    point,
                    centre,
                });
                if stage == 0 && self.pred.depth >= 2 {
                    self.opened.push(ball);
                    for f in self.found.iter().filter(|f| f.0 == ball) {
                        if let Contact::Ball(j) = f.1
                            && !self.opened.contains(&j)
                        {
                            self.opened.push(j);
                        }
                    }
                }
                continue;
            }
            let b = &sim.world.bodies()[sim.balls[ball].1.0 as usize];
            let resting = b.asleep
                || (b.linear_velocity.length() < 5e-3
                    && b.angular_velocity.length() * BALL_RADIUS < 5e-3);
            if sim.pocketed[ball].is_some() {
                self.pred.legs[li].end = LegEnd::Pocketed;
            } else if resting {
                self.pred.legs[li].end = LegEnd::Rest;
            } else {
                self.next_active.push(li);
            }
        }
        for &ball in &self.opened {
            let mut points = self.spare.pop().unwrap_or_default();
            points.push(ball_xz(sim, ball));
            self.pred.legs.push(Leg {
                ball,
                stage: 1,
                start_step: n,
                points,
                end: LegEnd::Limit,
            });
            self.next_active.push(self.pred.legs.len() - 1);
        }
        self.active = std::mem::take(&mut self.next_active);
        self.next_active = was;
        if self.active.is_empty() || n >= MAX_STEPS {
            self.pred.done = true;
        }
    }
}

/// Where ball `me` is, and where the contact is, at the first touch inside a step: the ball goes
/// on in a straight line from where it was (`snap`) at its velocity until it touches what it
/// touched, another ball (`partner`, also on a straight line) or the cushion face through `point`
/// with `n` its normal towards the ball. Falls back to the contact geometry the solver reported
/// when the line does not reach the touch inside the step.
fn touch(
    snap: &[(f64, f64, f64, f64)],
    me: usize,
    partner: Option<usize>,
    n: (f64, f64),
    point: (f64, f64),
    dt: f64,
) -> ((f64, f64), (f64, f64)) {
    let (x, z, vx, vz) = snap[me];
    let hit = match partner {
        Some(j) => {
            let (qx, qz, qvx, qvz) = snap[j];
            // |(p - q) + t (v - w)| = 2R, the earlier root.
            let (rx, rz, ux, uz) = (x - qx, z - qz, vx - qvx, vz - qvz);
            let a = ux * ux + uz * uz;
            let b = rx * ux + rz * uz;
            let c = rx * rx + rz * rz - 4.0 * BALL_RADIUS * BALL_RADIUS;
            let disc = b * b - a * c;
            (a > 1e-12 && disc >= 0.0).then(|| (-b - disc.sqrt()) / a)
        }
        None => {
            // The centre reaches the plane one radius off the face.
            let closing = -(vx * n.0 + vz * n.1);
            let gap = (x - point.0) * n.0 + (z - point.1) * n.1 - BALL_RADIUS;
            (closing > 1e-9).then(|| gap / closing)
        }
    };
    match hit {
        Some(t) if (-1e-9..=dt * 1.0001).contains(&t) => {
            let t = t.max(0.0);
            let centre = (x + vx * t, z + vz * t);
            let at = match partner {
                Some(j) => {
                    let q = (snap[j].0 + snap[j].2 * t, snap[j].1 + snap[j].3 * t);
                    (0.5 * (centre.0 + q.0), 0.5 * (centre.1 + q.1))
                }
                None => (centre.0 - n.0 * BALL_RADIUS, centre.1 - n.1 * BALL_RADIUS),
            };
            (centre, at)
        }
        _ => (
            (point.0 + n.0 * BALL_RADIUS, point.1 + n.1 * BALL_RADIUS),
            point,
        ),
    }
}

fn ball_index(c: Contact) -> usize {
    match c {
        Contact::Ball(j) => j,
        Contact::Cushion => usize::MAX,
    }
}

fn ball_xz(game: &PoolGame, ball: usize) -> (f64, f64) {
    let p = game.world.bodies()[game.balls[ball].1.0 as usize].position;
    (p.x, p.z)
}

fn ball_of(game: &PoolGame, body: u32) -> Option<usize> {
    game.balls.iter().position(|b| b.1.0 == body)
}

/// A fixed body a ball can bounce off: any table piece but the cloth bed and the slate under it.
fn is_obstacle(game: &PoolGame, body: u32) -> bool {
    game.pieces
        .get(body as usize)
        .is_some_and(|p| !matches!(p.surface, Surface::Cloth | Surface::Slate))
}

/// Fewer points for a polyline, for drawing: keeps the first and last point and the points where
/// the path bends by more than `tol` metres away from the straight line between kept points.
pub fn simplify(points: &[(f64, f64)], tol: f64, out: &mut Vec<(f64, f64)>) {
    out.clear();
    let Some(&first) = points.first() else {
        return;
    };
    out.push(first);
    let (mut anchor, mut last) = (first, 0);
    for (i, &p) in points.iter().enumerate().skip(1) {
        let (dx, dz) = (p.0 - anchor.0, p.1 - anchor.1);
        let len = dx.hypot(dz);
        let off = |q: (f64, f64)| {
            let (qx, qz) = (q.0 - anchor.0, q.1 - anchor.1);
            if len < 1e-12 {
                qx.hypot(qz)
            } else {
                (qx * dz - qz * dx).abs() / len
            }
        };
        if points[last + 1..i].iter().any(|&q| off(q) > tol) {
            anchor = points[i - 1];
            out.push(anchor);
            last = i - 1;
        }
    }
    let end = points[points.len() - 1];
    if out.last() != Some(&end) {
        out.push(end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::{CueState, Phase};
    use crate::play::PlaySession;
    use crate::pool::{BallSpec, Layout, SceneDesc};

    fn desc(balls: &[(u8, f64, f64)], squirt: f64) -> SceneDesc {
        SceneDesc {
            layout: Layout::Balls(
                balls
                    .iter()
                    .map(|&(number, x, z)| BallSpec { number, at: (x, z) })
                    .collect(),
            ),
            squirt,
            ..SceneDesc::default()
        }
    }

    fn shot(aim: (f64, f64), speed: f64, offset: (f64, f64)) -> Shot {
        let mut c = CueState::new(0);
        c.aim = aim;
        c.offset = offset;
        Shot {
            speed,
            ..c.shot(None)
        }
    }

    fn run(game: &PoolGame, shot: &Shot, depth: u8) -> Prediction {
        let mut p = Predictor::new();
        p.start(game, shot, depth).unwrap();
        while !p.advance(500) {}
        p.prediction().clone()
    }

    fn dir(points: &[(f64, f64)], from: usize, to: usize) -> (f64, f64) {
        let (dx, dz) = (points[to].0 - points[from].0, points[to].1 - points[from].1);
        let l = dx.hypot(dz);
        (dx / l, dz / l)
    }

    #[test]
    fn a_straight_hit_finds_the_ghost_ball_and_both_departures() {
        let g = PoolGame::new(&desc(&[(0, -0.5, 0.0), (1, 0.3, 0.0)], 0.0)).unwrap();
        let p = run(&g, &shot((1.0, 0.0), 2.0, (0.0, 0.0)), 2);
        let e = p.events[0];
        assert_eq!((e.stage, e.with, e.ball), (1, Contact::Ball(1), 0));
        assert!((e.centre.0 - (0.3 - 2.0 * BALL_RADIUS)).abs() < 1e-3 && e.centre.1.abs() < 1e-6);
        assert!((e.point.0 - (0.3 - BALL_RADIUS)).abs() < 1e-3);
        let legs: Vec<_> = p.legs.iter().map(|l| (l.ball, l.stage)).collect();
        assert_eq!(legs, vec![(0, 0), (0, 1), (1, 1)]);
        assert_eq!(p.legs[0].end, LegEnd::Contact(0));
        // The object ball goes on down the table to the far cushion: its second interaction.
        let second = p.events.iter().find(|e| e.ball == 1).unwrap();
        assert_eq!((second.stage, second.with), (2, Contact::Cushion));
        let far = g.table.half_length - BALL_RADIUS;
        assert!((second.centre.0 - far).abs() < 2e-3, "{:?}", second.centre);
        // Depth 1 stops at the first interaction.
        let p1 = run(&g, &shot((1.0, 0.0), 2.0, (0.0, 0.0)), 1);
        assert_eq!((p1.legs.len(), p1.events.len(), p1.done), (1, 1, true));
        assert!(
            run(&g, &shot((1.0, 0.0), 2.0, (0.0, 0.0)), 0)
                .legs
                .is_empty()
        );
    }

    #[test]
    fn a_cut_sends_the_object_ball_along_the_line_of_centres() {
        // Object ball 3 cm off the line: a cut. It leaves along the line from the ghost ball to its
        // centre (friction throw is a few degrees at most), the cue ball to the other side.
        let g = PoolGame::new(&desc(&[(0, -0.5, 0.0), (1, 0.3, 0.03)], 0.0)).unwrap();
        let p = run(&g, &shot((1.0, 0.0), 2.0, (0.0, 0.0)), 2);
        let e = p.events[0];
        assert_eq!(e.with, Contact::Ball(1));
        let (lx, lz) = (0.3 - e.centre.0, 0.03 - e.centre.1);
        let l = lx.hypot(lz);
        assert!(
            (l - 2.0 * BALL_RADIUS).abs() < 1e-3,
            "touching at the ghost: {l}"
        );
        let obj = p.legs.iter().find(|l| l.ball == 1).unwrap();
        let cue = p.legs.iter().find(|l| l.ball == 0 && l.stage == 1).unwrap();
        let (o, c) = (dir(&obj.points, 0, 10), dir(&cue.points, 0, 10));
        assert!(
            o.0 * lx / l + o.1 * lz / l > 0.995,
            "{o:?} vs ({}, {})",
            lx / l,
            lz / l
        );
        assert!(
            o.1 > 0.1 && c.1 < 0.0,
            "they part to either side: {o:?} {c:?}"
        );
    }

    #[test]
    fn a_bank_shot_comes_off_the_cushion_and_goes_on() {
        let g = PoolGame::new(&desc(&[(0, 0.0, 0.0)], 0.0)).unwrap();
        let p = run(&g, &shot((0.6, -0.8), 2.5, (0.0, 0.0)), 2);
        let e = p.events[0];
        assert_eq!((e.stage, e.with), (1, Contact::Cushion));
        assert!(
            (e.centre.1 + (g.table.half_width - BALL_RADIUS)).abs() < 2e-3,
            "{:?}",
            e.centre
        );
        let after = &p.legs[1];
        assert!(dir(&after.points, 0, 20).1 > 0.3, "back across the table");
        assert!(dir(&after.points, 0, 20).0 > 0.3, "and still going down it");
        // Its next contact is the far cushion (the second interaction) and then it stops.
        let second = p.events[1];
        assert_eq!((second.stage, second.with), (2, Contact::Cushion));
        assert_eq!(p.legs.len(), 2);
    }

    #[test]
    fn a_ball_that_stops_short_ends_at_rest_and_a_pocket_ends_the_path() {
        let g = PoolGame::new(&desc(&[(0, 0.0, 0.0)], 0.0)).unwrap();
        let p = run(&g, &shot((1.0, 0.0), 0.3, (0.0, 0.0)), 2);
        assert!(p.events.is_empty() && p.legs[0].end == LegEnd::Rest && p.steps < MAX_STEPS);
        // Into the corner pocket.
        let t = &g.table;
        let (cx, cz) = (t.half_length - 0.04, t.half_width - 0.04);
        let g = PoolGame::new(&desc(&[(0, cx - 0.5, cz - 0.5)], 0.0)).unwrap();
        let p = run(&g, &shot((1.0, 1.0), 2.0, (0.0, 0.0)), 2);
        assert_eq!(p.legs[0].end, LegEnd::Pocketed, "{:?}", p.events);
    }

    #[test]
    fn the_prediction_is_the_shot_bit_for_bit_with_spin_and_squirt() {
        // A cut with draw and side spin on a table with squirt: the paths the predictor drew are the
        // paths the balls then take, to the last bit, through the first and the second interaction.
        let d = desc(&[(0, -0.6, 0.05), (1, 0.2, 0.0), (2, 0.35, 0.3)], 0.03);
        let mut s = PlaySession::new(&d).unwrap();
        s.cue.aim = (1.0, -0.05);
        s.cue.rotate(0.02);
        s.cue.offset = (0.25, -0.2);
        s.cue.power = 0.55;
        assert_eq!(s.phase(), Phase::Aiming);
        let shot = s.next_shot();
        let mut p = Predictor::new();
        p.start(&s.game, &shot, 2).unwrap();
        while !p.advance(137) {}
        let pred = p.prediction().clone();
        assert!(
            pred.events.iter().any(|e| e.stage == 1) && pred.events.iter().any(|e| e.stage == 2)
        );
        let last = pred
            .legs
            .iter()
            .map(|l| l.start_step as usize + l.points.len() - 1)
            .max()
            .unwrap();
        s.fire().unwrap();
        for step in 1..=last {
            s.tick();
            for leg in &pred.legs {
                let k = step as isize - leg.start_step as isize;
                if k < 0 || k as usize >= leg.points.len() {
                    continue;
                }
                let b = &s.game.world.bodies()[s.game.balls[leg.ball].1.0 as usize];
                let got = leg.points[k as usize];
                assert_eq!(
                    (got.0.to_bits(), got.1.to_bits()),
                    (b.position.x.to_bits(), b.position.z.to_bits()),
                    "ball {} step {step}",
                    leg.ball
                );
            }
        }
        // The first interaction is the step in which the real balls first touch: the real world's
        // own contact log has the pair then and not before.
        let first = pred.events.iter().find(|e| e.stage == 1).unwrap();
        assert_eq!(first.with, Contact::Ball(1));
        let mut s2 = PlaySession::new(&d).unwrap();
        s2.cue = CueState {
            phase: Phase::Aiming,
            ..s.cue
        };
        s2.game.world.set_contact_log(true);
        s2.fire().unwrap();
        let ids = [s2.game.balls[0].1, s2.game.balls[1].1];
        for step in 1..=first.step {
            s2.game.world.clear_contact_log();
            s2.tick();
            let met = s2
                .game
                .world
                .contact_log()
                .iter()
                .any(|l| (l.contact.a, l.contact.b) == (ids[0], ids[1]));
            assert_eq!(met, step == first.step, "step {step}");
        }
    }

    #[test]
    fn updates_restart_on_change_and_reuse_buffers() {
        let g = PoolGame::new(&desc(&[(0, -0.5, 0.0), (1, 0.3, 0.0)], 0.0)).unwrap();
        let a = shot((1.0, 0.0), 2.0, (0.0, 0.0));
        let mut p = Predictor::new();
        // Small slices: it takes several calls and the same shot does not restart.
        assert!(!p.update(&g, &a, 2, 10));
        let mut calls = 1;
        while !p.update(&g, &a, 2, 10) {
            calls += 1;
            assert!(calls < 1000);
        }
        let steps = p.prediction().steps;
        assert!(calls > 3 && steps > 30);
        assert!(
            p.update(&g, &a, 2, 10),
            "a finished prediction stays finished"
        );
        assert_eq!(p.prediction().steps, steps);
        // A different aim restarts; so does another depth.
        let b = shot((1.0, 0.01), 2.0, (0.0, 0.0));
        assert!(!p.update(&g, &b, 2, 10));
        assert_eq!(p.prediction().steps, 10);
        assert!(!p.update(&g, &b, 1, 10) || p.prediction().depth == 1);
        assert_eq!(p.prediction().depth, 1);
        // The buffers of a finished prediction are kept for the next one.
        while !p.update(&g, &b, 1, 500) {}
        let held = p.spare.len() + p.prediction().legs.len();
        p.start(&g, &a, 2).unwrap();
        assert_eq!(p.spare.len() + p.prediction().legs.len(), held);
        assert_eq!(p.spare.len(), held - 1);
        // A strike the physics refuses leaves an empty, finished prediction.
        let bad = Shot { speed: 99.0, ..a };
        assert!(!p.update(&g, &bad, 2, 10) || p.prediction().done);
        assert!(p.prediction().done && p.prediction().legs.is_empty());
    }

    #[test]
    fn simplify_keeps_corners_and_drops_straight_runs() {
        let mut line: Vec<(f64, f64)> = (0..100).map(|i| (f64::from(i) * 0.01, 0.0)).collect();
        line.extend((1..100).map(|i| (0.99, f64::from(i) * 0.01)));
        let mut out = Vec::new();
        simplify(&line, 0.0005, &mut out);
        assert_eq!(out, vec![(0.0, 0.0), (0.99, 0.0), (0.99, 0.99)]);
        // A curve keeps enough points to stay within the tolerance.
        let arc: Vec<(f64, f64)> = (0..=200)
            .map(|i| {
                let a = f64::from(i) * 0.005;
                (a.sin(), 1.0 - a.cos())
            })
            .collect();
        simplify(&arc, 0.001, &mut out);
        assert!(out.len() > 4 && out.len() < arc.len() / 4, "{}", out.len());
        simplify(&[], 0.001, &mut out);
        assert!(out.is_empty());
        simplify(&[(1.0, 2.0)], 0.001, &mut out);
        assert_eq!(out, vec![(1.0, 2.0)]);
    }
}
