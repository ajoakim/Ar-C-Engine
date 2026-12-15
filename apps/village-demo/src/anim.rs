//! Animated props from explicit scene time (ADR-0109): the mill wheel turns, the tavern sign
//! swings, smoke rises from the chimneys. Everything is a pure function of the time, so a frame is
//! reproducible and a picture at `--time t` shows the same instant every run.

use engine_sdk::prelude::*;

/// Puffs per chimney.
pub const PUFFS: usize = 8;
/// Alpha levels of a puff, from dense to faint (index 0 is the youngest).
pub const LEVELS: usize = 8;
/// Seconds a puff lives.
pub const LIFE_S: f32 = 7.0;
/// Radians per second of the wheel (one turn in about 12 s).
pub const WHEEL_RATE: f32 = 0.5;

/// Angle of the water wheel at time `t` seconds.
#[must_use]
pub fn wheel_angle(t: f32) -> f32 {
    -WHEEL_RATE * t
}

/// Swing angle of the sign at time `t`: two incommensurate sines, within about 0.18 rad.
#[must_use]
pub fn sign_angle(t: f32) -> f32 {
    0.12 * (t * 1.7).sin() + 0.05 * (t * 3.1 + 1.0).sin()
}

/// One puff of smoke: position, radius and alpha level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puff {
    /// Where the puff is.
    pub at: Vec3,
    /// Radius in metres.
    pub radius: f32,
    /// Alpha level `0..LEVELS` (higher is fainter).
    pub level: usize,
}

/// Puff `i` of chimney number `chimney` (its top at `top`) at time `t`. A puff is born at the
/// chimney, rises, drifts downwind and widens and fades until `LIFE_S`, then starts again.
#[must_use]
pub fn puff(chimney: usize, i: usize, top: Vec3, t: f32) -> Puff {
    let phase = (chimney as f32 * 0.37 + i as f32 / PUFFS as f32).fract();
    let age = (t / LIFE_S + phase).fract();
    let wind = Vec3::new(0.55, 0.0, 0.2);
    let sway = 0.25 * (age * 9.0 + chimney as f32).sin();
    Puff {
        at: top + Vec3::new(sway, 0.3 + 6.0 * age, 0.0) + wind * (age * LIFE_S * 0.9),
        radius: 0.22 + 0.9 * age,
        level: ((age * LEVELS as f32) as usize).min(LEVELS - 1),
    }
}

/// Alpha of level `l`: dense at first, nearly clear at the end.
#[must_use]
pub fn level_alpha(l: usize) -> f32 {
    0.42 * (1.0 - l as f32 / LEVELS as f32).powi(2) + 0.02
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_turns_steadily_and_the_sign_swings_within_its_limit() {
        assert_eq!(wheel_angle(0.0), 0.0);
        assert!((wheel_angle(4.0) - 2.0 * wheel_angle(2.0)).abs() < 1e-6);
        let worst = (0..2000)
            .map(|i| sign_angle(i as f32 * 0.05).abs())
            .fold(0.0, f32::max);
        assert!(worst > 0.1 && worst < 0.18, "{worst}");
    }

    #[test]
    fn smoke_rises_widens_and_fades_and_starts_again() {
        let top = Vec3::new(3.0, 8.0, -2.0);
        let (mut last_y, mut last_r) = (f32::MIN, 0.0);
        // Follow one puff across its life by sampling the time at which it is at phase 0.
        for k in 0..20 {
            let p = puff(0, 0, top, k as f32 * LIFE_S / 20.0);
            if k > 0 && p.at.y > last_y {
                assert!(p.radius > last_r);
            }
            last_y = p.at.y;
            last_r = p.radius;
            assert!(p.at.y >= top.y + 0.3 - 1e-3 && p.level < LEVELS);
        }
        // After one life it is where it was.
        let (a, b) = (puff(2, 3, top, 1.3), puff(2, 3, top, 1.3 + LIFE_S));
        assert!(a.at.distance(b.at) < 1e-3 && a.level == b.level);
        assert!(level_alpha(0) > 3.0 * level_alpha(LEVELS - 1));
    }
}
