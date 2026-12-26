//! Bounce light (v1.39, ADR-0152): a probe volume baked from what the sun lights, so a sunlit
//! street wall or cobble throws warm light onto the shaded wall facing it.
//!
//! The scene is a set of yawed boxes with an albedo each and a ground plane. From every probe a
//! fan of rays finds the nearest surface; that surface radiates `albedo * (sun * (n . l) * visible
//! + fill)` back toward the probe (the same convention as the lit shader: a surface of albedo `a`
//! lit by `sun` shows `a * sun * (n . l)`). Rays that leave the scene add nothing: the sky is
//! already in the environment, so this volume is meant to be added to it
//! ([`ProbeSettings::fade`](crate::ProbeSettings)). Probes inside a box have no view of the street;
//! they take the mean of their open neighbours, so the blend at a wall does not darken. No GPU API
//! types; the shader twin is `probe_ambient` in `lit_textured.wgsl`.

use std::f64::consts::PI;

use glam::{DVec3, Vec3};

use crate::error::RenderError;
use crate::probe::{ProbeSh, ProbeVolume};

const Y00: f32 = 0.282_094_8;
const Y1: f32 = 0.488_602_5;
/// Rays start this far off a surface so they do not hit it again.
const BIAS: f64 = 0.02;

/// A box that blocks and reflects light, turned by `yaw` about Y (the convention of a placed
/// building: local = `(c dx - s dz, dy, s dx + c dz)` for `(s, c) = yaw.sin_cos()`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BounceBox {
    /// Middle of the box.
    pub center: DVec3,
    /// Half sizes along the box's own axes.
    pub half: DVec3,
    /// Turn about Y in radians.
    pub yaw: f64,
    /// Diffuse reflectance, linear RGB.
    pub albedo: [f32; 3],
}

/// The light the surfaces are lit by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BounceLight {
    /// Unit vector toward the sun.
    pub to_sun: Vec3,
    /// Sun colour as the lit shader multiplies it (`frame.light_color`), linear RGB.
    pub sun: [f32; 3],
    /// Sky light on every surface regardless of the sun (the constant ambient), linear RGB.
    pub fill: [f32; 3],
}

/// What [`bake_bounce_volume`] traces.
#[derive(Debug, Clone, Copy)]
pub struct BounceScene<'a> {
    /// The boxes.
    pub boxes: &'a [BounceBox],
    /// Height of the ground plane.
    pub ground_y: f64,
    /// Ground reflectance, linear RGB.
    pub ground_albedo: [f32; 3],
    /// Sun and sky.
    pub light: BounceLight,
    /// Surfaces farther than this from a probe do not bounce (metres).
    pub reach: f64,
}

struct Frame {
    s: f64,
    c: f64,
}

impl BounceBox {
    fn frame(&self) -> Frame {
        let (s, c) = self.yaw.sin_cos();
        Frame { s, c }
    }

    fn to_local(f: &Frame, v: DVec3) -> DVec3 {
        DVec3::new(f.c * v.x - f.s * v.z, v.y, f.s * v.x + f.c * v.z)
    }

    fn to_world(f: &Frame, v: DVec3) -> DVec3 {
        DVec3::new(f.c * v.x + f.s * v.z, v.y, -f.s * v.x + f.c * v.z)
    }

    /// Whether the point is inside.
    fn contains(&self, p: DVec3) -> bool {
        let l = Self::to_local(&self.frame(), p - self.center).abs();
        l.x < self.half.x && l.y < self.half.y && l.z < self.half.z
    }

    /// Distance along the ray to the box (from outside) and the outward normal there.
    fn hit(&self, o: DVec3, d: DVec3) -> Option<(f64, DVec3)> {
        let f = self.frame();
        let (lo, ld) = (Self::to_local(&f, o - self.center), Self::to_local(&f, d));
        let (mut t0, mut t1, mut axis, mut sign) = (0.0f64, f64::INFINITY, 3usize, 0.0f64);
        for a in 0..3 {
            if ld[a].abs() < 1.0e-12 {
                if lo[a].abs() > self.half[a] {
                    return None;
                }
                continue;
            }
            let (ta, tb) = (
                (-self.half[a] - lo[a]) / ld[a],
                (self.half[a] - lo[a]) / ld[a],
            );
            let (near, far) = (ta.min(tb), ta.max(tb));
            if near > t0 {
                t0 = near;
                axis = a;
                sign = if ld[a] > 0.0 { -1.0 } else { 1.0 };
            }
            t1 = t1.min(far);
            if t0 > t1 {
                return None;
            }
        }
        if axis == 3 {
            return None; // the origin is inside
        }
        let mut n = DVec3::ZERO;
        n[axis] = sign;
        Some((t0, Self::to_world(&f, n)))
    }

    /// Radius of a sphere round the box.
    fn radius(&self) -> f64 {
        self.half.length()
    }
}

/// Nearest surface along the ray within `reach`: distance, outward normal, albedo.
fn nearest(
    scene: &BounceScene<'_>,
    near: &[usize],
    o: DVec3,
    d: DVec3,
) -> Option<(f64, DVec3, [f32; 3])> {
    let mut best: Option<(f64, DVec3, [f32; 3])> = None;
    for &i in near {
        let b = &scene.boxes[i];
        if let Some((t, n)) = b.hit(o, d)
            && t <= scene.reach
            && best.is_none_or(|x| t < x.0)
        {
            best = Some((t, n, b.albedo));
        }
    }
    if d.y < -1.0e-9 {
        let t = (scene.ground_y - o.y) / d.y;
        if t > 0.0 && t <= scene.reach && best.is_none_or(|x| t < x.0) {
            best = Some((t, DVec3::Y, scene.ground_albedo));
        }
    }
    best
}

/// Radiance a surface at `p` with normal `n` and albedo `a` sends back.
fn outgoing(scene: &BounceScene<'_>, near: &[usize], p: DVec3, n: DVec3, a: [f32; 3]) -> [f32; 3] {
    let l = scene.light;
    let to_sun = l.to_sun.as_dvec3();
    let ndl = n.dot(to_sun).max(0.0);
    let o = p + n * BIAS;
    let lit = ndl > 0.0
        && !near
            .iter()
            .any(|&i| scene.boxes[i].hit(o, to_sun).is_some());
    let k = if lit { ndl as f32 } else { 0.0 };
    std::array::from_fn(|c| a[c] * (l.sun[c] * k + l.fill[c]))
}

/// Fibonacci directions on the sphere.
fn directions(samples: u32) -> Vec<DVec3> {
    let golden = PI * (3.0 - 5.0f64.sqrt());
    (0..samples)
        .map(|i| {
            let y = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(samples);
            let r = (1.0 - y * y).sqrt();
            let phi = golden * f64::from(i);
            DVec3::new(r * phi.cos(), y, r * phi.sin())
        })
        .collect()
}

/// Bake the bounce of `scene` into a probe volume (`samples` rays per probe). Deterministic; the
/// rows of probes run on as many threads as the machine has.
///
/// # Errors
/// The volume parameters are invalid (see [`ProbeVolume::new`]) or `samples` is 0.
pub fn bake_bounce_volume(
    origin: DVec3,
    spacing: f32,
    dims: [u32; 3],
    samples: u32,
    scene: &BounceScene<'_>,
) -> Result<ProbeVolume, RenderError> {
    if samples == 0 {
        return Err(RenderError::InvalidLight("bounce bake needs samples"));
    }
    let dirs = directions(samples);
    let (w, h, d) = (dims[0] as usize, dims[1] as usize, dims[2] as usize);
    let at = |x: usize, y: usize, z: usize| {
        origin + DVec3::new(x as f64, y as f64, z as f64) * f64::from(spacing)
    };
    let four_pi = 4.0 * std::f32::consts::PI;
    let norm = four_pi / samples as f32;
    let scale = [Y00, 2.0 / 3.0 * Y1, 2.0 / 3.0 * Y1, 2.0 / 3.0 * Y1];
    let bake_probe = |x: usize, y: usize, z: usize| -> Option<ProbeSh> {
        let p = at(x, y, z);
        if p.y <= scene.ground_y || scene.boxes.iter().any(|b| b.contains(p)) {
            return None;
        }
        let near: Vec<usize> = scene
            .boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| (b.center - p).length() <= scene.reach + b.radius())
            .map(|(i, _)| i)
            .collect();
        let mut sh = [[0.0f32; 3]; 4];
        for dir in &dirs {
            let Some((t, n, a)) = nearest(scene, &near, p, *dir) else {
                continue;
            };
            let l = outgoing(scene, &near, p + *dir * t, n, a);
            let v = dir.as_vec3();
            let basis = [Y00, Y1 * v.y, Y1 * v.z, Y1 * v.x];
            for (acc, b) in sh.iter_mut().zip(basis) {
                for (a, l) in acc.iter_mut().zip(l) {
                    *a += l * b;
                }
            }
        }
        for (acc, k) in sh.iter_mut().zip(scale) {
            acc.iter_mut().for_each(|a| *a *= norm * k);
        }
        Some(sh)
    };
    // One row (fixed y and z) per job.
    let rows: Vec<(usize, usize)> = (0..d).flat_map(|z| (0..h).map(move |y| (y, z))).collect();
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let mut baked: Vec<Option<ProbeSh>> = vec![None; w * h * d];
    std::thread::scope(|s| {
        let chunk = rows.len().div_ceil(threads).max(1);
        let jobs: Vec<_> = rows
            .chunks(chunk)
            .map(|part| {
                let bake_probe = &bake_probe;
                s.spawn(move || {
                    part.iter()
                        .flat_map(|&(y, z)| (0..w).map(move |x| (x, y, z)))
                        .map(|(x, y, z)| bake_probe(x, y, z))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let mut next = 0;
        for j in jobs {
            for probe in j.join().expect("bounce bake thread") {
                baked[next] = probe;
                next += 1;
            }
        }
    });
    // Closed probes (inside a box or under the ground) take the mean of their open neighbours;
    // a few sweeps reach through a wall.
    for _ in 0..3 {
        let prev = baked.clone();
        for z in 0..d {
            for y in 0..h {
                for x in 0..w {
                    let i = (z * h + y) * w + x;
                    if prev[i].is_some() {
                        continue;
                    }
                    let mut sum = [[0.0f32; 3]; 4];
                    let mut n = 0.0f32;
                    for (dx, dy, dz) in [
                        (-1i32, 0i32, 0i32),
                        (1, 0, 0),
                        (0, -1, 0),
                        (0, 1, 0),
                        (0, 0, -1),
                        (0, 0, 1),
                    ] {
                        let (nx, ny, nz) = (x as i32 + dx, y as i32 + dy, z as i32 + dz);
                        if nx < 0
                            || ny < 0
                            || nz < 0
                            || nx >= w as i32
                            || ny >= h as i32
                            || nz >= d as i32
                        {
                            continue;
                        }
                        if let Some(sh) = &prev[((nz as usize * h) + ny as usize) * w + nx as usize]
                        {
                            for (a, b) in sum.iter_mut().zip(sh) {
                                for (a, b) in a.iter_mut().zip(b) {
                                    *a += b;
                                }
                            }
                            n += 1.0;
                        }
                    }
                    if n > 0.0 {
                        sum.iter_mut().flatten().for_each(|a| *a /= n);
                        baked[i] = Some(sum);
                    }
                }
            }
        }
    }
    let coeffs = baked
        .into_iter()
        .map(|p| p.unwrap_or([[0.0; 3]; 4]))
        .collect();
    ProbeVolume::new(origin, spacing, dims, coeffs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> BounceLight {
        BounceLight {
            to_sun: Vec3::new(0.0, 1.0, 0.0),
            sun: [1.0, 1.0, 1.0],
            fill: [0.0; 3],
        }
    }

    #[test]
    fn a_yawed_box_is_hit_on_the_face_that_faces_the_ray() {
        let b = BounceBox {
            center: DVec3::new(10.0, 1.0, 0.0),
            half: DVec3::new(1.0, 1.0, 3.0),
            yaw: std::f64::consts::FRAC_PI_2,
            albedo: [0.5; 3],
        };
        // Turned a quarter turn, the 3 m half-size lies along world x: the near face is at x = 7.
        let (t, n) = b.hit(DVec3::new(0.0, 1.0, 0.0), DVec3::X).expect("hit");
        assert!((t - 7.0).abs() < 1.0e-9, "t {t}");
        assert!((n - DVec3::NEG_X).length() < 1.0e-9, "n {n:?}");
        assert!(b.contains(DVec3::new(12.5, 1.0, 0.5)));
        assert!(!b.contains(DVec3::new(10.0, 1.0, 2.0)));
    }

    #[test]
    fn a_sunlit_wall_lights_the_shaded_ground_facing_it_and_a_shadowed_one_does_not() {
        // A tall wall east of the probe, the sun straight over the wall's face (west): its face
        // toward the probe is lit by a sun at the west horizon, so it bounces light west.
        let wall = BounceBox {
            center: DVec3::new(5.0, 3.0, 0.0),
            half: DVec3::new(0.5, 3.0, 20.0),
            yaw: 0.0,
            albedo: [0.8, 0.4, 0.2],
        };
        let mut scene = BounceScene {
            boxes: std::slice::from_ref(&wall),
            ground_y: 0.0,
            ground_albedo: [0.0; 3],
            light: BounceLight {
                to_sun: Vec3::new(-0.9, 0.1, 0.0).normalize(),
                sun: [1.0; 3],
                fill: [0.0; 3],
            },
            reach: 30.0,
        };
        let lit = bake_bounce_volume(DVec3::new(0.0, 1.0, 0.0), 1.0, [2, 2, 2], 256, &scene)
            .expect("bake");
        let toward = lit.evaluate(Vec3::new(0.5, 0.5, 0.5), Vec3::X);
        let away = lit.evaluate(Vec3::new(0.5, 0.5, 0.5), Vec3::NEG_X);
        assert!(
            toward[0] > 0.1,
            "a normal facing the wall is lit: {toward:?}"
        );
        assert!(
            toward[0] > toward[1] && toward[1] > toward[2],
            "the wall's colour {toward:?}"
        );
        assert!(toward[0] > away[0] * 3.0, "toward {toward:?} away {away:?}");
        // Sun on the far side of the wall: the wall's near face is dark.
        scene.light.to_sun = Vec3::new(0.9, 0.1, 0.0).normalize();
        let dark = bake_bounce_volume(DVec3::new(0.0, 1.0, 0.0), 1.0, [2, 2, 2], 256, &scene)
            .expect("bake");
        let d = dark.evaluate(Vec3::new(0.5, 0.5, 0.5), Vec3::X);
        assert!(d[0] < 0.01, "a shaded wall bounces nothing: {d:?}");
    }

    #[test]
    fn a_probe_inside_a_box_takes_its_neighbours_and_an_open_scene_bakes_to_zero() {
        let sun_only = light();
        let empty = BounceScene {
            boxes: &[],
            ground_y: -100.0,
            ground_albedo: [0.5; 3],
            light: sun_only,
            reach: 10.0,
        };
        let v = bake_bounce_volume(DVec3::ZERO, 1.0, [2, 2, 2], 32, &empty).expect("bake");
        assert!(v.coeffs.iter().flatten().flatten().all(|c| *c == 0.0));
        // A block fills the middle probe column.
        let block = BounceBox {
            center: DVec3::new(1.0, 1.0, 1.0),
            half: DVec3::splat(0.4),
            yaw: 0.0,
            albedo: [0.5; 3],
        };
        let scene = BounceScene {
            boxes: std::slice::from_ref(&block),
            ground_y: -0.5,
            ground_albedo: [0.4; 3],
            light: sun_only,
            reach: 10.0,
        };
        let v = bake_bounce_volume(DVec3::ZERO, 1.0, [3, 3, 3], 128, &scene).expect("bake");
        let inside = v.coeffs[(9 + 3) + 1];
        assert!(
            inside.iter().flatten().any(|c| *c != 0.0),
            "the closed probe is filled from its neighbours"
        );
    }
}
