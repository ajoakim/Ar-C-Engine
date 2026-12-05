//! Shadow-caster selection for ray-traced shadows (16-04d): the view frustum relaxed along the
//! light directions, so cells outside the view whose shadow can fall into it still reach the
//! acceleration structure.
//!
//! Math: a caster at `p` shadows the receivers `q = p - s L` for `s` in `[0, reach]` (`L` is the
//! unit direction toward the light). A receiver inside a plane `(n, d)` has `n.q + d >= 0`, so
//! `n.p + d >= s (n.L) >= reach * min(0, n.L)`. The plane `d' = d + reach * max(0, -(n.L))`
//! therefore keeps every caster whose shadow segment can enter the frustum (conservative, loose
//! at the corners). With several lights the terms add, a superset of each single light. The
//! normal need not be unit length.

use engine_sdk::DVec3;

/// Frustum planes (`[a, b, c, d]`, inward normals) relaxed for casters whose shadow reaches the
/// frustum along any of `to_lights` within `reach_m`. No lights returns the strict planes.
#[must_use]
pub fn caster_frustum(planes: &[[f64; 4]; 6], to_lights: &[DVec3], reach_m: f64) -> [[f64; 4]; 6] {
    let mut out = *planes;
    for p in &mut out {
        let n = DVec3::new(p[0], p[1], p[2]);
        for l in to_lights {
            p[3] += reach_m * (-n.dot(*l)).max(0.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lod::{Bound, View, frustum_visible};

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        }
        fn dir(&mut self) -> DVec3 {
            loop {
                let v = DVec3::new(self.next(), self.next(), self.next()) * 2.0 - DVec3::ONE;
                if v.length_squared() > 0.01 && v.length_squared() <= 1.0 {
                    return v.normalize();
                }
            }
        }
    }

    /// Perspective frustum planes (unit inward normals) for an eye looking along `f`.
    fn planes(eye: DVec3, f: DVec3, tan_half_y: f64, aspect: f64, near: f64) -> [[f64; 4]; 6] {
        let up0 = if f.y.abs() < 0.99 { DVec3::Y } else { DVec3::X };
        let r = f.cross(up0).normalize();
        let u = r.cross(f);
        let (ty, tx) = (tan_half_y, tan_half_y * aspect);
        let mk = |n: DVec3, through: DVec3| {
            let n = n.normalize();
            [n.x, n.y, n.z, -n.dot(through)]
        };
        [
            mk(f, eye + f * near),
            mk(r + f * tx, eye),
            mk(-r + f * tx, eye),
            mk(u + f * ty, eye),
            mk(-u + f * ty, eye),
            mk(-f, eye + f * 1e9),
        ]
    }

    fn inside(p: &[[f64; 4]; 6], q: DVec3) -> bool {
        p.iter()
            .all(|a| a[0] * q.x + a[1] * q.y + a[2] * q.z + a[3] >= 0.0)
    }

    #[test]
    fn never_misses_a_caster_whose_shadow_enters_the_frustum() {
        let mut rng = Rng(7);
        let (mut kept, mut strict_kept, mut total) = (0u64, 0u64, 0u64);
        let mut tested = 0;
        for _ in 0..200 {
            // altitude log-uniform over 50 m to 2000 km without powf: a random decade times 1..10
            let mut alt = 50.0 * (1.0 + 9.0 * rng.next());
            for _ in 0..(rng.next() * 4.0) as u32 {
                alt *= 10.0;
            }
            alt = alt.min(2000e3);
            let up = rng.dir();
            let eye = up * (6.371e6 + alt);
            let f = rng.dir();
            let strict = planes(eye, f, 0.25 + 0.6 * rng.next(), 1.0 + rng.next(), 1.0);
            let lights = [rng.dir(), rng.dir()];
            let reach = 1e3 + rng.next() * 299e3;
            let relaxed = caster_frustum(&strict, &lights, reach);
            // receivers inside the strict frustum, within 400 km of the eye
            let mut found = 0;
            while found < 40 {
                // uniform in the 400 km ball without cbrt: rejection from the cube
                let v = DVec3::new(
                    2.0 * rng.next() - 1.0,
                    2.0 * rng.next() - 1.0,
                    2.0 * rng.next() - 1.0,
                );
                if v.length_squared() > 1.0 {
                    continue;
                }
                let q = eye + v * 400e3;
                if !inside(&strict, q) {
                    continue;
                }
                found += 1;
                for l in &lights {
                    let p = q + *l * (rng.next() * reach);
                    assert!(inside(&relaxed, p), "missed caster");
                    let b = Bound {
                        center: p,
                        radius: 10.0,
                    };
                    let v = View {
                        eye,
                        proj_scale: 1.0,
                        frustum: Some(relaxed),
                    };
                    assert!(frustum_visible(&v, &b));
                    tested += 1;
                }
            }
            for _ in 0..200 {
                let p = eye + rng.dir() * rng.next() * 400e3;
                total += 1;
                kept += u64::from(inside(&relaxed, p));
                strict_kept += u64::from(inside(&strict, p));
            }
        }
        println!(
            "caster_frustum: {tested} caster checks, 0 misses; strict frustum holds {:.1}%, caster frustum keeps {:.1}% of random points within 400 km of the eye (the false-keep excess)",
            100.0 * strict_kept as f64 / total as f64,
            100.0 * kept as f64 / total as f64
        );
    }

    #[test]
    fn swept_sphere_intersecting_the_frustum_is_kept() {
        let strict = planes(DVec3::ZERO, DVec3::Z, 0.55, 1.0, 1.0);
        let l = DVec3::new(1.0, 0.0, 0.0);
        // Sphere 60 km to the left of the frustum at 10 km depth; light to +x shadows toward -x?
        // Shadow goes along -L, so a caster at +x shadows toward -x: a caster right of the
        // frustum reaches it; one on the left does not.
        let right = Bound {
            center: DVec3::new(20e3, 0.0, 10e3),
            radius: 100.0,
        };
        let left = Bound {
            center: DVec3::new(-20e3, 0.0, 10e3),
            radius: 100.0,
        };
        let v = |p| View {
            eye: DVec3::ZERO,
            proj_scale: 1.0,
            frustum: Some(p),
        };
        assert!(!frustum_visible(&v(strict), &right));
        let relaxed = caster_frustum(&strict, &[l], 30e3);
        assert!(frustum_visible(&v(relaxed), &right));
        assert!(!frustum_visible(&v(relaxed), &left));
    }

    #[test]
    fn no_light_returns_strict_planes() {
        let strict = planes(DVec3::ZERO, DVec3::Z, 0.55, 1.0, 1.0);
        assert_eq!(caster_frustum(&strict, &[], 1e5), strict);
    }
}
