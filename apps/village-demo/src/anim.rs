//! Animated props from explicit scene time (ADR-0109): the mill wheel turns, the tavern sign
//! swings, smoke rises from the chimneys. Everything is a pure function of the time, so a frame is
//! reproducible and a picture at `--time t` shows the same instant every run.

use engine_sdk::prelude::*;

/// Puffs per chimney.
pub const PUFFS: usize = 10;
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
    /// Slow roll of the sprite about the view axis, radians.
    pub roll: f32,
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
        radius: 0.3 + 1.5 * age,
        level: ((age * LEVELS as f32) as usize).min(LEVELS - 1),
        roll: phase * 40.0 + age * 0.9 * if chimney.is_multiple_of(2) { 1.0 } else { -1.0 },
    }
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Smooth value noise, tiling not needed (the sprite fades to nothing at its edge).
fn vnoise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (u, w) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (xi as i32, yi as i32);
    let a = hash(xi, yi) + (hash(xi + 1, yi) - hash(xi, yi)) * u;
    let b = hash(xi, yi + 1) + (hash(xi + 1, yi + 1) - hash(xi, yi + 1)) * u;
    a + (b - a) * w
}

/// RGBA8 (sRGB) of one smoke sprite, `n` x `n`: a few overlapping lobes whose edges are broken up
/// by turbulence so the cloud dissolves into wisps instead of ending in a round rim. The colour is
/// a warm grey, darker towards the bottom of the sprite. Deterministic.
#[must_use]
pub fn smoke_texture(n: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    let lobes = [
        (0.0f32, 0.0f32, 0.55f32),
        (-0.28, 0.12, 0.38),
        (0.3, -0.1, 0.36),
        (0.05, 0.3, 0.3),
    ];
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (
                (i as f32 + 0.5) / n as f32 * 2.0 - 1.0,
                1.0 - (j as f32 + 0.5) / n as f32 * 2.0,
            );
            // Domain warp, then a lobe field.
            let wx = x + 0.22 * (vnoise(x * 3.0 + 7.0, y * 3.0) - 0.5);
            let wy = y + 0.22 * (vnoise(x * 3.0, y * 3.0 + 13.0) - 0.5);
            let mut d = 0.0f32;
            for (cx, cy, r) in lobes {
                let q = ((wx - cx).powi(2) + (wy - cy).powi(2)).sqrt() / r;
                d = d.max(1.0 - q);
            }
            let fbm = 0.5 * vnoise(x * 4.0, y * 4.0)
                + 0.3 * vnoise(x * 9.0 + 3.0, y * 9.0)
                + 0.2 * vnoise(x * 19.0, y * 19.0 + 5.0);
            let edge = ((x * x + y * y).sqrt()).clamp(0.0, 1.0);
            let a = ((d * 1.05 + (fbm - 0.5) * 0.9).clamp(0.0, 1.0)).powf(1.1)
                * (1.0 - edge * edge * edge);
            let shade = 0.8 + 0.2 * (y * 0.5 + 0.5) + 0.12 * (fbm - 0.5);
            let c = [0.80, 0.77, 0.74].map(|k| (k * shade * 255.0).clamp(0.0, 255.0) as u8);
            out.extend_from_slice(&[c[0], c[1], c[2], (a * 255.0) as u8]);
        }
    }
    out
}

/// Alpha of level `l`: dense at first, nearly clear at the end.
#[must_use]
pub fn level_alpha(l: usize) -> f32 {
    0.85 * (1.0 - l as f32 / LEVELS as f32).powi(2) + 0.03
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
    fn the_smoke_sprite_is_soft_irregular_and_clear_at_its_edge() {
        let n = 64usize;
        let t = smoke_texture(n as u32);
        assert_eq!(t.len(), n * n * 4);
        let a = |i: usize, j: usize| t[(j * n + i) * 4 + 3];
        assert!(a(0, 0) == 0 && a(n - 1, n / 2) == 0);
        assert!(a(n / 2, n / 2) > 100);
        let mid = t.chunks(4).filter(|p| p[3] > 20 && p[3] < 230).count();
        assert!(mid > n * n / 6, "mostly soft: {mid}");
        assert_eq!(t, smoke_texture(n as u32));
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
