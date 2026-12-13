//! The cue and the aiming state of the pool window (Phase 66, AIM-01..04; ADR-0082).
//!
//! `CueState` is plain data and arithmetic: where the cue points, how hard it hits, where on the
//! ball it hits and how high the butt is. `shot` turns it into the `Shot` the physics takes, so a
//! played session is data a replay trace can hold. The geometry of the cue stick (`pose`) is the
//! one `PoolGame::strike` uses to find the strike point, so what is drawn is what is struck.
//! Nothing here touches a window or a GPU.

use crate::pool::{BALL_RADIUS, PoolGame, Shot};
use physics_core::DVec3;

/// Ball-centre speed of a full-power strike, m/s (a hard break is about 9).
pub const MAX_SPEED: f64 = 8.0;
/// Speed of the faintest strike, m/s.
pub const MIN_SPEED: f64 = 0.15;
/// Largest strike offset as a fraction of the ball radius (the physics refuses more than 0.5).
pub const MAX_OFFSET: f64 = 0.45;
/// Highest butt elevation as a slope (about 19 degrees).
pub const MAX_ELEVATION: f64 = 0.35;
/// Length of the cue, m.
pub const CUE_LENGTH: f64 = 1.47;
/// Gap between the tip and the ball when the cue rests, m.
pub const TIP_GAP: f64 = 0.012;
/// How far the cue is drawn back at full power, m.
pub const MAX_PULLBACK: f64 = 0.28;
/// Steps a shot may take to settle (30 s at 240 Hz); the replay stops there too.
pub const SETTLE_STEPS: u32 = 7200;

/// What the player is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Lining up a shot.
    Aiming,
    /// Moving the cue ball (ball in hand) before the next shot.
    InHand,
    /// The balls are moving.
    Rolling,
}

/// Aim, power, strike point and elevation of the next strike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CueState {
    /// Ball index in the game (the cue ball).
    pub ball: usize,
    /// Unit direction on the cloth `(x, z)`.
    pub aim: (f64, f64),
    /// 0 to 1; the speed grows with its square so the soft end is easy to hit.
    pub power: f64,
    /// Strike point `(right, up)` as fractions of the radius, seen from the cue.
    pub offset: (f64, f64),
    /// Butt elevation as a slope.
    pub elevation: f64,
    pub phase: Phase,
    /// Where the cue ball would be put in hand.
    pub hand: (f64, f64),
}

/// Where the cue is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CuePose {
    /// Travel direction of the cue (unit, pointing down a little when elevated).
    pub dir: DVec3,
    /// The strike point on the ball surface.
    pub strike: DVec3,
    /// The tip of the cue, drawn back by the power.
    pub tip: DVec3,
}

impl CueState {
    pub fn new(ball: usize) -> Self {
        Self {
            ball,
            aim: (1.0, 0.0),
            power: 0.4,
            offset: (0.0, 0.0),
            elevation: 0.0,
            phase: Phase::Aiming,
            hand: (0.0, 0.0),
        }
    }

    /// Turn the aim by `radians` (positive turns from +x towards +z).
    pub fn rotate(&mut self, radians: f64) {
        let (s, c) = radians.sin_cos();
        let (x, z) = self.aim;
        let (nx, nz) = (x * c - z * s, x * s + z * c);
        let l = (nx * nx + nz * nz).sqrt();
        self.aim = (nx / l, nz / l);
    }

    /// Point the cue from `from` towards `to` (cloth coordinates). False (and no change) when the
    /// two are closer than a millimetre.
    pub fn aim_at(&mut self, from: (f64, f64), to: (f64, f64)) -> bool {
        let (dx, dz) = (to.0 - from.0, to.1 - from.1);
        let l = (dx * dx + dz * dz).sqrt();
        if !(l.is_finite() && l > 1e-3) {
            return false;
        }
        self.aim = (dx / l, dz / l);
        true
    }

    pub fn add_power(&mut self, delta: f64) {
        self.power = (self.power + delta).clamp(0.0, 1.0);
    }

    /// The power that gives ball-centre speed `speed` (the inverse of `speed`), clamped to 0..1.
    pub fn power_for_speed(speed: f64) -> f64 {
        ((speed - MIN_SPEED) / (MAX_SPEED - MIN_SPEED))
            .max(0.0)
            .sqrt()
            .min(1.0)
    }

    /// Move the strike point; it stays inside the circle of `MAX_OFFSET`.
    pub fn move_offset(&mut self, dx: f64, dy: f64) {
        let (x, y) = (self.offset.0 + dx, self.offset.1 + dy);
        let l = (x * x + y * y).sqrt();
        self.offset = if l > MAX_OFFSET {
            (x / l * MAX_OFFSET, y / l * MAX_OFFSET)
        } else {
            (x, y)
        };
    }

    pub fn add_elevation(&mut self, delta: f64) {
        self.elevation = (self.elevation + delta).clamp(0.0, MAX_ELEVATION);
    }

    /// Back to a level cue at the centre of the ball.
    pub fn centre(&mut self) {
        self.offset = (0.0, 0.0);
        self.elevation = 0.0;
    }

    /// Ball-centre speed of the strike.
    pub fn speed(&self) -> f64 {
        MIN_SPEED + (MAX_SPEED - MIN_SPEED) * self.power * self.power
    }

    /// The strike as data; `place` is the ball-in-hand position to carry with it.
    pub fn shot(&self, place: Option<(f64, f64)>) -> Shot {
        Shot {
            ball: self.ball,
            aim: self.aim,
            speed: self.speed(),
            offset: self.offset,
            elevation: self.elevation,
            settle_steps: SETTLE_STEPS,
            place,
        }
    }

    /// The cue at `center` (the cue ball's centre): the strike point is the one
    /// `PoolGame::strike` computes, the tip is drawn back from it by the gap and the power.
    pub fn pose(&self, center: DVec3) -> CuePose {
        let flat = DVec3::new(self.aim.0, 0.0, self.aim.1);
        let raw = DVec3::new(flat.x, -self.elevation, flat.z);
        let dir = raw / raw.length();
        let right = DVec3::new(-flat.z, 0.0, flat.x);
        let up = right.cross(dir);
        let (side, rise) = self.offset;
        let depth = (1.0 - side * side - rise * rise).max(0.0).sqrt();
        let strike = center + (right * side + up * rise - dir * depth) * BALL_RADIUS;
        let tip = strike - dir * (TIP_GAP + self.power * MAX_PULLBACK);
        CuePose { dir, strike, tip }
    }
}

/// Pull of the cursor, in metres on the cloth, that sets full power in a mouse drag.
pub const DRAG_FULL: f64 = 0.6;
/// Smallest pull that counts as a drag (below it a click is a click), m.
pub const DRAG_MIN: f64 = 0.01;

/// A mouse pull-back (Phase 68, FRC-02): the button goes down at `start` (a point on the cloth),
/// and the cursor moving away from the aim direction sets the power, `DRAG_FULL` metres of pull
/// being full power. Plain data: the window turns events into calls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    start: (f64, f64),
    power0: f64,
    pull: f64,
    pulled: bool,
}

impl Drag {
    /// Start a drag at cloth point `start`; `cue.power` is remembered for a cancel.
    pub fn new(start: (f64, f64), cue: &CueState) -> Self {
        Self {
            start,
            power0: cue.power,
            pull: 0.0,
            pulled: false,
        }
    }

    /// Move the cursor to cloth point `at`: once the pull passes `DRAG_MIN` the power follows it.
    pub fn update(&mut self, cue: &mut CueState, at: (f64, f64)) {
        self.pull = -((at.0 - self.start.0) * cue.aim.0 + (at.1 - self.start.1) * cue.aim.1);
        self.pulled |= self.pull > DRAG_MIN;
        if self.pulled {
            cue.power = (self.pull / DRAG_FULL).clamp(0.0, 1.0);
        }
    }

    /// The button went up: true when the shot is to be taken. A click that never pulled shoots at
    /// the power already set; a pull that was let back under `DRAG_MIN` is a cancel (the power is
    /// restored and nothing is shot).
    pub fn release(self, cue: &mut CueState) -> bool {
        if !self.pulled || self.pull > DRAG_MIN {
            return true;
        }
        cue.power = self.power0;
        false
    }

    /// Give the drag up: the power goes back to what it was.
    pub fn cancel(self, cue: &mut CueState) {
        cue.power = self.power0;
    }
}

/// The filled part of the power meter as `(from, to, zone)` fractions of its length, one piece per
/// colour zone: 0 to 0.5 green (zone 0), 0.5 to 0.8 amber (1), 0.8 to 1 red (2). Empty pieces are
/// left out.
pub fn meter_fill(power: f64) -> Vec<(f64, f64, usize)> {
    let p = power.clamp(0.0, 1.0);
    [(0.0, 0.5), (0.5, 0.8), (0.8, 1.0)]
        .iter()
        .enumerate()
        .filter(|(_, z)| p > z.0)
        .map(|(k, z)| (z.0, p.min(z.1), k))
        .collect()
}

/// What the aim line ends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Contact {
    /// The cue ball would hit this ball (index in the game).
    Ball(usize),
    /// A cushion.
    Cushion,
}

/// The straight path of the cue ball along `aim` from ball `from`: where its centre is when it
/// first touches another ball or a cushion nose line (pockets are ignored), and what it touches.
pub fn aim_line(game: &PoolGame, from: usize, aim: (f64, f64)) -> ((f64, f64), Contact) {
    let id = game.balls[from].1;
    let p = game.world.bodies()[id.0 as usize].position;
    let (px, pz) = (p.x, p.z);
    let (dx, dz) = aim;
    let mut best = f64::INFINITY;
    let mut hit = Contact::Cushion;
    // Cushions: the centre stops one radius from the nose lines.
    let (lx, lz) = (
        game.table.half_length - BALL_RADIUS,
        game.table.half_width - BALL_RADIUS,
    );
    for (pos, dir, lim) in [(px, dx, lx), (pz, dz, lz)] {
        if dir > 1e-12 {
            best = best.min((lim - pos) / dir);
        } else if dir < -1e-12 {
            best = best.min((-lim - pos) / dir);
        }
    }
    // Balls: solve |c + t d - q| = 2R.
    for (j, &(_, bid)) in game.balls.iter().enumerate() {
        if j == from || game.pocketed[j].is_some() {
            continue;
        }
        let q = game.world.bodies()[bid.0 as usize].position;
        let (ex, ez) = (q.x - px, q.z - pz);
        let along = ex * dx + ez * dz;
        if along <= 0.0 {
            continue;
        }
        let miss2 = ex * ex + ez * ez - along * along;
        let reach2 = (2.0 * BALL_RADIUS) * (2.0 * BALL_RADIUS) - miss2;
        if reach2 < 0.0 {
            continue;
        }
        let t = along - reach2.sqrt();
        if t >= 0.0 && t < best {
            best = t;
            hit = Contact::Ball(j);
        }
    }
    ((px + dx * best, pz + dz * best), hit)
}

/// The point of the cloth plane (height of a ball centre) under the cursor, for a pinhole camera
/// at `eye` looking at `target` with `tan_half_fov` the tangent of half the vertical field of view,
/// in a window of `size` pixels and the cursor at `(x, y)` pixels from the top left. `None` when
/// the ray does not go down to the plane.
pub fn cursor_on_cloth(
    eye: DVec3,
    target: DVec3,
    tan_half_fov: f64,
    size: (f64, f64),
    cursor: (f64, f64),
) -> Option<(f64, f64)> {
    let f = (target - eye).normalize();
    let right = f.cross(DVec3::Y).normalize();
    let up = right.cross(f);
    let aspect = size.0 / size.1;
    let u = (2.0 * cursor.0 / size.0 - 1.0) * tan_half_fov * aspect;
    let v = (1.0 - 2.0 * cursor.1 / size.1) * tan_half_fov;
    let d = f + right * u + up * v;
    if d.y >= -1e-9 {
        return None;
    }
    let t = (BALL_RADIUS - eye.y) / d.y;
    let p = eye + d * t;
    Some((p.x, p.z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pool::{BallSpec, Layout, SceneDesc};

    fn game(balls: &[(u8, f64, f64)]) -> PoolGame {
        let desc = SceneDesc {
            layout: Layout::Balls(
                balls
                    .iter()
                    .map(|&(number, x, z)| BallSpec { number, at: (x, z) })
                    .collect(),
            ),
            ..SceneDesc::default()
        };
        PoolGame::new(&desc).unwrap()
    }

    #[test]
    fn rotation_keeps_the_aim_unit_and_turns_from_x_to_z() {
        let mut c = CueState::new(0);
        c.rotate(std::f64::consts::FRAC_PI_2);
        assert!(c.aim.0.abs() < 1e-12 && (c.aim.1 - 1.0).abs() < 1e-12);
        for _ in 0..1000 {
            c.rotate(0.0137);
        }
        assert!(((c.aim.0 * c.aim.0 + c.aim.1 * c.aim.1) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn aiming_at_a_point_and_refusing_the_ball_itself() {
        let mut c = CueState::new(0);
        assert!(c.aim_at((0.0, 0.0), (0.0, -2.0)));
        assert_eq!(c.aim, (0.0, -1.0));
        let before = c;
        assert!(!c.aim_at((0.3, 0.3), (0.3005, 0.3)));
        assert_eq!(c, before);
    }

    #[test]
    fn power_offset_and_elevation_are_limited() {
        let mut c = CueState::new(0);
        c.add_power(5.0);
        assert_eq!(c.power, 1.0);
        assert!((c.speed() - MAX_SPEED).abs() < 1e-12);
        c.add_power(-5.0);
        assert_eq!(c.speed(), MIN_SPEED);
        c.add_power(0.5);
        assert!(
            c.speed() < MIN_SPEED + 0.3 * (MAX_SPEED - MIN_SPEED),
            "soft end is fine"
        );
        c.move_offset(1.0, 1.0);
        let l = (c.offset.0 * c.offset.0 + c.offset.1 * c.offset.1).sqrt();
        assert!((l - MAX_OFFSET).abs() < 1e-12 && c.offset.0 > 0.0 && c.offset.1 > 0.0);
        c.add_elevation(9.0);
        assert_eq!(c.elevation, MAX_ELEVATION);
        c.centre();
        assert_eq!((c.offset, c.elevation), ((0.0, 0.0), 0.0));
    }

    #[test]
    fn the_meter_fill_covers_zero_to_power_in_zones() {
        assert!(meter_fill(0.0).is_empty());
        assert_eq!(meter_fill(0.3), vec![(0.0, 0.3, 0)]);
        assert_eq!(meter_fill(0.65), vec![(0.0, 0.5, 0), (0.5, 0.65, 1)]);
        let full = meter_fill(1.0);
        assert_eq!(full.len(), 3);
        assert_eq!((full[0].0, full[2].1), (0.0, 1.0));
        for w in full.windows(2) {
            assert_eq!(w[0].1, w[1].0, "no gaps");
        }
    }

    #[test]
    fn power_for_speed_inverts_speed() {
        let mut c = CueState::new(0);
        for k in 0..=20 {
            c.power = f64::from(k) / 20.0;
            assert!((CueState::power_for_speed(c.speed()) - c.power).abs() < 1e-12);
        }
        assert_eq!(CueState::power_for_speed(0.0), 0.0);
        assert_eq!(CueState::power_for_speed(99.0), 1.0);
    }

    #[test]
    fn a_pull_back_sets_the_power_and_a_cancel_or_click_keeps_the_rules() {
        let mut c = CueState::new(0);
        c.aim = (1.0, 0.0);
        c.power = 0.4;
        // Pull back (against the aim) by a third of the full pull: power a third, the shot goes.
        let mut d = Drag::new((0.5, 0.2), &c);
        d.update(&mut c, (0.5 - DRAG_FULL / 3.0, 0.2));
        assert!((c.power - 1.0 / 3.0).abs() < 1e-12);
        // Sideways and forward motion do not count; far past full pull clamps.
        d.update(&mut c, (0.5 - 5.0, 0.9));
        assert_eq!(c.power, 1.0);
        d.update(&mut c, (0.9, 0.2));
        assert_eq!(c.power, 0.0, "pushed forward after pulling: no power");
        assert!(
            !d.release(&mut c),
            "let back under the minimum pull cancels"
        );
        assert_eq!(c.power, 0.4);
        // A click that never pulled shoots at the power that was set.
        let mut d = Drag::new((0.5, 0.2), &c);
        d.update(&mut c, (0.5 - DRAG_MIN * 0.5, 0.2));
        assert!(d.release(&mut c) && c.power == 0.4);
        // A held pull shoots at the pulled power; cancel restores.
        let mut d = Drag::new((0.0, 0.0), &c);
        d.update(&mut c, (-0.3, 0.0));
        assert!(c.power == 0.5 && d.release(&mut c));
        d.cancel(&mut c);
        assert_eq!(c.power, 0.4);
        // The pull is along the aim whatever its direction.
        c.aim = (0.0, -1.0);
        let mut d = Drag::new((0.0, 0.0), &c);
        d.update(&mut c, (0.0, 0.3));
        assert!((c.power - 0.5).abs() < 1e-12);
    }

    #[test]
    fn every_reachable_state_makes_a_shot_the_physics_accepts() {
        let mut g = game(&[(0, -0.5, 0.0), (1, 0.5, 0.0)]);
        let mut c = CueState::new(0);
        for k in 0..40 {
            c.rotate(0.3);
            c.add_power(0.37);
            c.add_power(-0.2 * f64::from(k % 3));
            c.move_offset(
                0.2 * (f64::from(k) * 0.7).sin(),
                0.2 * (f64::from(k) * 1.3).cos(),
            );
            c.add_elevation(0.05 * (f64::from(k % 5) - 2.0));
            let s = c.shot(None);
            let mut probe = g.clone();
            probe
                .strike(&s)
                .unwrap_or_else(|e| panic!("state {k}: {e}"));
        }
        // The data is what the state said.
        let s = c.shot(Some((0.1, 0.2)));
        assert_eq!(
            (s.aim, s.offset, s.elevation, s.place),
            (c.aim, c.offset, c.elevation, Some((0.1, 0.2)))
        );
        g.strike(&s).unwrap();
    }

    #[test]
    fn the_cue_stick_pose_matches_the_strike_the_physics_makes() {
        // The ball takes spin about the axis (strike point - centre) x dir, so a cue drawn through
        // `pose.strike` along `pose.dir` is the one that was struck: check the lever arm.
        let mut g = game(&[(0, 0.0, 0.0)]);
        let mut c = CueState::new(0);
        c.rotate(0.7);
        c.offset = (0.3, 0.2);
        c.elevation = 0.1;
        c.power = 0.6;
        let center = g.world.bodies()[g.balls[0].1.0 as usize].position;
        let pose = c.pose(center);
        g.strike(&c.shot(None)).unwrap();
        let b = &g.world.bodies()[g.balls[0].1.0 as usize];
        let impulse = pose.dir * (crate::pool::BALL_MASS * c.speed());
        let torque = (pose.strike - center).cross(impulse);
        let want = torque / (0.4 * crate::pool::BALL_MASS * BALL_RADIUS * BALL_RADIUS);
        assert!(
            (b.angular_velocity - want).length() < 1e-9,
            "{:?} vs {want:?}",
            b.angular_velocity
        );
        assert!((pose.strike - center).length() - BALL_RADIUS < 1e-12);
        // The tip is drawn back along the cue by the gap plus the power.
        let back = (pose.strike - pose.tip).length();
        assert!((back - (TIP_GAP + c.power * MAX_PULLBACK)).abs() < 1e-12);
    }

    #[test]
    fn the_aim_line_stops_on_the_first_ball_or_cushion() {
        let g = game(&[(0, 0.0, 0.0), (1, 0.5, 0.0), (2, 0.8, 0.0)]);
        let (end, hit) = aim_line(&g, 0, (1.0, 0.0));
        assert_eq!(hit, Contact::Ball(1));
        assert!((end.0 - (0.5 - 2.0 * BALL_RADIUS)).abs() < 1e-9 && end.1.abs() < 1e-12);
        // A cut: the ghost ball touches at the right distance from the object ball.
        let g = game(&[(0, 0.0, 0.0), (1, 0.5, 0.02)]);
        let (end, hit) = aim_line(&g, 0, (1.0, 0.0));
        assert_eq!(hit, Contact::Ball(1));
        let d = ((end.0 - 0.5).powi(2) + (end.1 - 0.02).powi(2)).sqrt();
        assert!((d - 2.0 * BALL_RADIUS).abs() < 1e-9);
        // A miss goes to the far cushion; behind the ball does not count.
        let (end, hit) = aim_line(&g, 0, (-1.0, 0.0));
        assert_eq!(hit, Contact::Cushion);
        assert!((end.0 + (g.table.half_length - BALL_RADIUS)).abs() < 1e-9);
        let (end, _) = aim_line(&g, 0, (0.0, 1.0));
        assert!((end.1 - (g.table.half_width - BALL_RADIUS)).abs() < 1e-9);
    }

    /// Project a cloth point to pixels with the same pinhole model (the reverse of the cursor ray).
    fn project(eye: DVec3, target: DVec3, tan: f64, size: (f64, f64), p: DVec3) -> (f64, f64) {
        let f = (target - eye).normalize();
        let right = f.cross(DVec3::Y).normalize();
        let up = right.cross(f);
        let d = p - eye;
        let z = d.dot(f);
        let (u, v) = (d.dot(right) / z, d.dot(up) / z);
        let aspect = size.0 / size.1;
        (
            (u / (tan * aspect) + 1.0) * 0.5 * size.0,
            (1.0 - v / tan) * 0.5 * size.1,
        )
    }

    #[test]
    fn the_cursor_ray_round_trips_through_the_camera() {
        let (eye, target, tan) = (DVec3::new(0.1, 1.9, 1.6), DVec3::new(0.0, 0.0, 0.1), 0.5);
        let size = (1280.0, 720.0);
        for (x, z) in [(0.0, 0.0), (0.9, -0.4), (-1.1, 0.5), (0.3, 0.55)] {
            let px = project(eye, target, tan, size, DVec3::new(x, BALL_RADIUS, z));
            let (hx, hz) = cursor_on_cloth(eye, target, tan, size, px).unwrap();
            assert!(
                (hx - x).abs() < 1e-9 && (hz - z).abs() < 1e-9,
                "{x} {z} -> {hx} {hz}"
            );
        }
        // Looking nearly level, the top of the window is above the horizon: no cloth there.
        let (low_eye, low_target) = (DVec3::new(0.0, 0.5, 1.0), DVec3::new(0.0, 0.4, 0.0));
        assert!(cursor_on_cloth(low_eye, low_target, tan, size, (640.0, 0.0)).is_none());
        assert!(cursor_on_cloth(low_eye, low_target, tan, size, (640.0, 700.0)).is_some());
    }
}
