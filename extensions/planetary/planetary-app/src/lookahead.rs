//! Camera motion tracking and the predicted pose for streaming lookahead.
//!
//! The terrain system evaluates its LOD selection a second time for the pose returned by
//! [`MotionTracker::predict`] and requests the cells only that pose needs at a lower priority
//! than the cells the camera needs now. Everything here is a pure function of the sequence of
//! `(dt, pose)` samples fed to [`MotionTracker::update`]: no clock, no hashed containers, so a
//! recorded path replayed twice gives the same predictions bit for bit.

use engine_sdk::{DQuat, DVec3};

/// Time constant (s) of the velocity smoothing.
const TAU_VELOCITY: f64 = 0.3;
/// Time constant (s) of the acceleration smoothing (of the smoothed velocity's rate of change).
const TAU_ACCEL: f64 = 0.6;
/// Time constant (s) of the angular velocity smoothing.
const TAU_ANGULAR: f64 = 0.3;

/// Lookahead settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookaheadParams {
    /// Longest horizon (s) the prediction may look ahead; 0 (or less) disables the lookahead.
    pub max_horizon_s: f64,
    /// Horizon (s) at constant speed; it grows with acceleration along the velocity (up to
    /// twice) and shrinks while braking (down to half), never beyond `max_horizon_s`.
    pub base_horizon_s: f64,
    /// Speed (m/s) below which nothing is predicted (hovering needs no lookahead).
    pub min_speed: f64,
    /// Largest turn (radians) the predicted orientation is rotated by.
    pub max_turn_rad: f64,
    /// The predicted altitude is never below this fraction of the current altitude, so a
    /// descent is not predicted into the ground (the budget could not serve those cells).
    pub altitude_floor_frac: f64,
}

impl Default for LookaheadParams {
    fn default() -> Self {
        Self {
            max_horizon_s: 3.0,
            base_horizon_s: 1.5,
            min_speed: 1.0,
            max_turn_rad: 0.6,
            altitude_floor_frac: 0.3,
        }
    }
}

impl LookaheadParams {
    /// The lookahead is off.
    #[must_use]
    pub fn off() -> Self {
        Self {
            max_horizon_s: 0.0,
            ..Self::default()
        }
    }

    /// Horizon `h` seconds (base half of it), or off for `h <= 0`; the example's `--lookahead`.
    #[must_use]
    pub fn with_horizon(h: f64) -> Self {
        if h > 0.0 {
            Self {
                max_horizon_s: h,
                base_horizon_s: 0.5 * h,
                ..Self::default()
            }
        } else {
            Self::off()
        }
    }

    /// Whether the lookahead is on.
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.max_horizon_s.is_finite()
            && self.max_horizon_s > 0.0
            && self.base_horizon_s.is_finite()
            && self.base_horizon_s > 0.0
    }
}

/// A predicted camera pose.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Predicted {
    pub pos: DVec3,
    pub rot: DQuat,
    /// How far ahead (s) this pose is.
    pub horizon_s: f64,
}

/// Smoothed velocity, acceleration and angular velocity of the camera.
#[derive(Clone, Debug, Default)]
pub struct MotionTracker {
    prev: Option<(DVec3, DQuat)>,
    vel: DVec3,
    acc: DVec3,
    ang: DVec3,
    /// Samples folded in (velocity needs 2, acceleration 3).
    samples: u32,
}

fn finite3(v: DVec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn blend(dt: f64, tau: f64) -> f64 {
    1.0 - (-dt / tau).exp()
}

impl MotionTracker {
    /// Forgets the history (after a teleport or a pose override).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Smoothed velocity (m/s).
    #[must_use]
    pub fn velocity(&self) -> DVec3 {
        self.vel
    }

    /// Smoothed acceleration (m/s^2).
    #[must_use]
    pub fn acceleration(&self) -> DVec3 {
        self.acc
    }

    /// Folds in the pose reached after `dt` seconds. Non-positive or non-finite `dt` and
    /// non-finite poses are ignored.
    pub fn update(&mut self, dt: f64, pos: DVec3, rot: DQuat) {
        if !(dt.is_finite() && dt > 0.0) || !finite3(pos) || !rot.is_finite() {
            return;
        }
        if let Some((p0, q0)) = self.prev {
            let v_inst = (pos - p0) / dt;
            let a = blend(dt, TAU_VELOCITY);
            let old = self.vel;
            self.vel = if self.samples == 0 {
                v_inst
            } else {
                old + (v_inst - old) * a
            };
            if self.samples >= 1 {
                let acc_inst = (self.vel - old) / dt;
                let b = blend(dt, TAU_ACCEL);
                self.acc += (acc_inst - self.acc) * b;
            }
            let dq = (rot * q0.inverse()).normalize();
            let (axis, mut angle) = dq.to_axis_angle();
            if angle > std::f64::consts::PI {
                angle -= std::f64::consts::TAU;
            }
            let w_inst = axis * (angle / dt);
            let c = blend(dt, TAU_ANGULAR);
            self.ang = if self.samples == 0 {
                w_inst
            } else {
                self.ang + (w_inst - self.ang) * c
            };
            self.samples = self.samples.saturating_add(1);
        }
        self.prev = Some((pos, rot));
    }

    /// The horizon (s) for the current motion, or `None` when too slow, not yet tracked or the
    /// lookahead is off. `max_horizon_s` bounds it; acceleration along the velocity lengthens it
    /// (up to 2 x `base_horizon_s`), braking shortens it (down to 0.5 x).
    #[must_use]
    pub fn horizon(&self, p: &LookaheadParams) -> Option<f64> {
        if !p.enabled() || self.samples < 2 {
            return None;
        }
        let speed = self.vel.length();
        if !(speed.is_finite() && speed >= p.min_speed.max(1e-9)) {
            return None;
        }
        let a_par = self.acc.dot(self.vel / speed);
        let trend = (a_par * p.base_horizon_s / speed).clamp(-0.5, 1.0);
        let trend = if trend.is_finite() { trend } else { 0.0 };
        Some((p.base_horizon_s * (1.0 + trend)).min(p.max_horizon_s))
    }

    /// The predicted pose: `pos + v H + a H^2 / 2` with the acceleration limited so the speed
    /// can at most double or vanish within the horizon, and the current orientation turned by
    /// the smoothed angular velocity times `H` (at most `max_turn_rad`).
    #[must_use]
    pub fn predict(&self, p: &LookaheadParams) -> Option<Predicted> {
        let h = self.horizon(p)?;
        let (pos, rot) = self.prev?;
        let speed = self.vel.length();
        let a_max = speed / h;
        let a_len = self.acc.length();
        let acc = if a_len > a_max && a_len > 0.0 {
            self.acc * (a_max / a_len)
        } else {
            self.acc
        };
        let pred_pos = pos + self.vel * h + acc * (0.5 * h * h);
        let w = self.ang.length();
        let turn = (w * h).min(p.max_turn_rad.max(0.0));
        let pred_rot = if w > 1e-12 && turn > 0.0 {
            (DQuat::from_axis_angle(self.ang / w, turn) * rot).normalize()
        } else {
            rot
        };
        if !finite3(pred_pos) || !pred_rot.is_finite() {
            return None;
        }
        Some(Predicted {
            pos: pred_pos,
            rot: pred_rot,
            horizon_s: h,
        })
    }
}

/// Raises a predicted position so its altitude is at least `frac` of the current altitude
/// (`surface_radius_at` gives the terrain radius along a direction). Positions already above
/// the floor are returned unchanged.
#[must_use]
pub fn clamp_predicted_altitude(
    pred: DVec3,
    altitude_now: f64,
    frac: f64,
    surface_radius_at: &dyn Fn(DVec3) -> f64,
) -> DVec3 {
    let len = pred.length();
    if !len.is_finite() || len <= 0.0 || !altitude_now.is_finite() || altitude_now <= 0.0 {
        return pred;
    }
    let dir = pred / len;
    let floor = surface_radius_at(dir) + altitude_now * frac.clamp(0.0, 1.0);
    if len < floor { dir * floor } else { pred }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 30.0;

    fn feed(
        t: &mut MotionTracker,
        n: usize,
        pos0: DVec3,
        vel: DVec3,
        acc: DVec3,
    ) -> (DVec3, DVec3) {
        let mut p = pos0;
        let mut v = vel;
        for _ in 0..n {
            v += acc * DT;
            p += v * DT;
            t.update(DT, p, DQuat::IDENTITY);
        }
        (p, v)
    }

    #[test]
    fn untracked_slow_or_disabled_predicts_nothing() {
        let p = LookaheadParams::default();
        let mut t = MotionTracker::default();
        assert!(t.predict(&p).is_none());
        t.update(DT, DVec3::new(7e6, 0.0, 0.0), DQuat::IDENTITY);
        assert!(t.predict(&p).is_none(), "one sample has no velocity");
        feed(
            &mut t,
            60,
            DVec3::new(7e6, 0.0, 0.0),
            DVec3::ZERO,
            DVec3::ZERO,
        );
        assert!(t.predict(&p).is_none(), "hovering");
        let mut m = MotionTracker::default();
        feed(
            &mut m,
            60,
            DVec3::new(7e6, 0.0, 0.0),
            DVec3::X * 500.0,
            DVec3::ZERO,
        );
        assert!(m.predict(&p).is_some());
        assert!(m.predict(&LookaheadParams::off()).is_none());
    }

    #[test]
    fn constant_velocity_extrapolates_linearly_over_the_base_horizon() {
        let p = LookaheadParams::default();
        let mut t = MotionTracker::default();
        let (last, v) = feed(
            &mut t,
            90,
            DVec3::new(7e6, 0.0, 0.0),
            DVec3::Y * 800.0,
            DVec3::ZERO,
        );
        let pr = t.predict(&p).unwrap();
        assert!(
            (pr.horizon_s - p.base_horizon_s).abs() < 1e-6,
            "{}",
            pr.horizon_s
        );
        let want = last + v * pr.horizon_s;
        assert!((pr.pos - want).length() < 1.0, "{:?} vs {want:?}", pr.pos);
    }

    #[test]
    fn horizon_grows_with_acceleration_shrinks_with_braking_and_is_capped() {
        let p = LookaheadParams::default();
        let mut cruise = MotionTracker::default();
        feed(&mut cruise, 120, DVec3::ZERO, DVec3::X * 400.0, DVec3::ZERO);
        let mut speedup = MotionTracker::default();
        feed(
            &mut speedup,
            120,
            DVec3::ZERO,
            DVec3::X * 400.0,
            DVec3::X * 600.0,
        );
        let mut brake = MotionTracker::default();
        feed(
            &mut brake,
            120,
            DVec3::ZERO,
            DVec3::X * 4000.0,
            DVec3::X * -600.0,
        );
        let (hc, hs, hb) = (
            cruise.horizon(&p).unwrap(),
            speedup.horizon(&p).unwrap(),
            brake.horizon(&p).unwrap(),
        );
        assert!(hs > hc && hc > hb, "{hs} {hc} {hb}");
        assert!(hs <= p.max_horizon_s + 1e-12, "capped: {hs}");
        assert!(hb >= 0.5 * p.base_horizon_s - 1e-9, "{hb}");
        let tight = LookaheadParams {
            max_horizon_s: 1.0,
            ..p
        };
        assert!((speedup.horizon(&tight).unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn braking_never_predicts_a_reversal() {
        let p = LookaheadParams::default();
        let mut t = MotionTracker::default();
        // Hard braking: the raw quadratic would overshoot backwards.
        feed(&mut t, 20, DVec3::ZERO, DVec3::X * 300.0, DVec3::X * -250.0);
        let pr = t.predict(&p).unwrap();
        let (last, _) = t.prev.unwrap();
        assert!(
            pr.pos.x >= last.x - 1e-6,
            "moved backwards: {} < {}",
            pr.pos.x,
            last.x
        );
    }

    #[test]
    fn predicted_turn_is_capped() {
        let p = LookaheadParams::default();
        let mut t = MotionTracker::default();
        let mut pos = DVec3::ZERO;
        for i in 0..90 {
            pos += DVec3::X * 100.0 * DT;
            // 2 rad/s about Y.
            t.update(DT, pos, DQuat::from_rotation_y(2.0 * DT * f64::from(i)));
        }
        let pr = t.predict(&p).unwrap();
        let last = DQuat::from_rotation_y(2.0 * DT * 89.0);
        let turn = pr.rot.angle_between(last);
        assert!(turn <= p.max_turn_rad + 1e-9, "{turn}");
        assert!(turn > 0.5 * p.max_turn_rad, "{turn}");
    }

    #[test]
    fn tracker_ignores_bad_samples_and_is_deterministic() {
        let p = LookaheadParams::default();
        let run = || {
            let mut t = MotionTracker::default();
            feed(
                &mut t,
                50,
                DVec3::new(7e6, 1.0, 2.0),
                DVec3::new(300.0, 20.0, -5.0),
                DVec3::Z * 40.0,
            );
            t.update(0.0, DVec3::ZERO, DQuat::IDENTITY);
            t.update(DT, DVec3::new(f64::NAN, 0.0, 0.0), DQuat::IDENTITY);
            t.update(f64::NAN, DVec3::ZERO, DQuat::IDENTITY);
            t.predict(&p).unwrap()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn altitude_floor_lifts_a_prediction_into_the_ground() {
        let surf = |_d: DVec3| 6.0e6;
        let above = DVec3::new(6.0e6 + 900.0, 0.0, 0.0);
        assert_eq!(clamp_predicted_altitude(above, 1000.0, 0.3, &surf), above);
        let under = DVec3::new(5.9e6, 0.0, 0.0);
        let fixed = clamp_predicted_altitude(under, 1000.0, 0.3, &surf);
        assert!((fixed.length() - (6.0e6 + 300.0)).abs() < 1e-6);
        assert!(fixed.x > 0.0);
    }
}
