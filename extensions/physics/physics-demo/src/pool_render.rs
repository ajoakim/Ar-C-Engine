//! The pool picture: a small CPU ray tracer for a `PoolGame` (POL-03; ADR-0078).
//!
//! Boxes (cloth, rubber, wood, slate) and numbered balls under one overhead lamp: Lambert plus
//! Blinn highlights, a soft lamp shadow from four jittered lamp positions, analytic ambient
//! occlusion of the balls on the cloth and under each other, green light bounced up from the cloth
//! and a faint reflection of the room in the glossy balls. Balls carry their number, stripe and
//! the cue ball its dots in body space, so spin is visible from frame to frame. Rows are rendered
//! on scoped threads; every pixel is independent, so the picture does not depend on the thread
//! count.

use crate::pool::{BALL_COLORS, BALL_RADIUS, PoolGame, Surface};
use crate::{Camera, Image, ray_box, ray_sphere};
use physics_core::{DQuat, DVec3};

/// 3x5 digit bitmaps, one row per `u8` (bit 2 is the left column).
pub(crate) const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// Angular radius (cosine) of a number disc and of a cue-ball dot.
pub(crate) const DISC_COS: f64 = 0.9;
pub(crate) const DOT_COS: f64 = 0.985;

pub(crate) fn srgb(c: [u8; 3]) -> DVec3 {
    DVec3::new(f64::from(c[0]), f64::from(c[1]), f64::from(c[2])) / 255.0
}

/// Whether the digit string of `number` has ink at disc coordinates `(u, v)` (each in -1..1,
/// `u` to the right, `v` up).
fn digit_ink(number: u8, u: f64, v: f64) -> bool {
    let digits: Vec<u8> = if number >= 10 {
        vec![number / 10, number % 10]
    } else {
        vec![number]
    };
    let cell = if digits.len() == 2 { 0.2 } else { 0.3 };
    let cols = 4 * digits.len() - 1;
    let x = (u + 0.5 * cell * cols as f64) / cell;
    let y = (0.5 * cell * 5.0 - v) / cell;
    if x < 0.0 || y < 0.0 || y >= 5.0 || x >= cols as f64 {
        return false;
    }
    let (col, row) = (x as usize, y as usize);
    let (which, c) = (col / 4, col % 4);
    if c == 3 {
        return false;
    }
    DIGITS[usize::from(digits[which])][row] >> (2 - c) & 1 == 1
}

/// Colour (sRGB, 0..1) of ball `number` at the unit direction `q` in the ball's own frame, and
/// whether the point is paint (as opposed to the white of a stripe or a disc).
pub fn ball_color(number: u8, q: DVec3) -> DVec3 {
    let white = srgb(BALL_COLORS[0]);
    let ink = DVec3::splat(0.07);
    if number == 0 {
        let dot = [q.x.abs(), q.y.abs(), q.z.abs()]
            .iter()
            .any(|c| *c > DOT_COS);
        return if dot { srgb([190, 40, 40]) } else { white };
    }
    let paint = srgb(BALL_COLORS[usize::from(number)]);
    let stripe = number >= 9;
    let base = if stripe && q.x.abs() > 0.55 {
        white
    } else {
        paint
    };
    if q.z.abs() > DISC_COS {
        // Looking at the +z spot the ball's x runs left to right; at -z it is mirrored.
        let s = (1.0 - DISC_COS * DISC_COS).sqrt();
        let u = q.x / s * q.z.signum();
        let v = q.y / s;
        return if digit_ink(number, u, v) { ink } else { white };
    }
    base
}

#[derive(Clone, Copy)]
enum Kind {
    Box(Surface),
    Diamond,
    Ball(usize),
    Floor,
}

struct Hit {
    t: f64,
    n: DVec3,
    kind: Kind,
}

struct BoxObj {
    center: DVec3,
    orientation: DQuat,
    half: DVec3,
    reach: f64,
    surface: Surface,
    diamond: bool,
}

struct BallObj {
    center: DVec3,
    inv: DQuat,
    number: u8,
}

/// The pearl sights on the rails (look only, no collision): three between each pair of pockets.
fn diamonds(t: &crate::pool::Table) -> Vec<BoxObj> {
    let y = t.rail_height + 0.0005;
    let reach = t.cushion_half * 2.0_f64.sqrt() * 2.0 + t.rail_width * 0.5;
    let mut out = Vec::new();
    let mut put = |x: f64, z: f64| {
        let half = DVec3::new(0.007, 0.0006, 0.007);
        out.push(BoxObj {
            center: DVec3::new(x, y, z),
            orientation: DQuat::from_xyzw(
                0.0,
                0.382_683_432_365_089_8,
                0.0,
                0.923_879_532_511_286_7,
            ),
            half,
            reach: half.length(),
            surface: Surface::Wood,
            diamond: true,
        });
    };
    for sz in [-1.0, 1.0] {
        for k in [1.0, 2.0, 3.0] {
            for sx in [-1.0, 1.0] {
                put(sx * t.half_length * k * 0.25, sz * (t.half_width + reach));
            }
        }
    }
    for sx in [-1.0, 1.0] {
        for k in [-1.0, 0.0, 1.0] {
            put(sx * (t.half_length + reach), k * t.half_width * 0.5);
        }
    }
    out
}

/// A frozen copy of what the picture shows.
pub struct PoolView {
    boxes: Vec<BoxObj>,
    balls: Vec<BallObj>,
    lamp: DVec3,
    floor_y: f64,
}

/// Lamp position over the middle of the table.
const LAMP: DVec3 = DVec3::new(0.0, 1.35, 0.1);
/// Half size of the square the lamp samples are spread over.
const LAMP_SPREAD: f64 = 0.3;

impl PoolView {
    pub fn new(game: &PoolGame) -> Self {
        let boxes = game
            .pieces
            .iter()
            .map(|p| BoxObj {
                center: p.center,
                orientation: p.orientation,
                half: p.half,
                reach: p.half.length(),
                surface: p.surface,
                diamond: false,
            })
            .chain(diamonds(&game.table))
            .collect();
        let balls = game
            .balls
            .iter()
            .map(|&(number, id)| {
                let b = &game.world.bodies()[id.0 as usize];
                BallObj {
                    center: b.position,
                    inv: b.orientation.inverse(),
                    number,
                }
            })
            .collect();
        Self {
            boxes,
            balls,
            lamp: LAMP,
            floor_y: -game.table.shaft_depth - 0.45,
        }
    }

    fn trace(&self, o: DVec3, d: DVec3, max_t: f64) -> Option<Hit> {
        let mut best: Option<Hit> = None;
        let mut take = |t: f64, n: DVec3, kind: Kind| {
            if t < max_t && best.as_ref().is_none_or(|b| t < b.t) {
                best = Some(Hit { t, n, kind });
            }
        };
        for b in &self.boxes {
            // Bounding sphere first: most boxes are nowhere near the ray.
            let m = o - b.center;
            let t_close = -m.dot(d);
            if (m + d * t_close).length_squared() > b.reach * b.reach {
                continue;
            }
            if let Some((t, n)) = ray_box(o, d, b.center, b.orientation, b.half) {
                take(
                    t,
                    n,
                    if b.diamond {
                        Kind::Diamond
                    } else {
                        Kind::Box(b.surface)
                    },
                );
            }
        }
        for (i, b) in self.balls.iter().enumerate() {
            if let Some((t, n)) = ray_sphere(o, d, b.center, BALL_RADIUS) {
                take(t, n, Kind::Ball(i));
            }
        }
        if d.y < -1e-9 {
            let t = (self.floor_y - o.y) / d.y;
            if t > 1e-6 {
                take(t, DVec3::Y, Kind::Floor);
            }
        }
        best
    }

    fn lit(&self, o: DVec3, d: DVec3, lamp: DVec3) -> DVec3 {
        let Some(h) = self.trace(o, d, f64::INFINITY) else {
            return DVec3::splat(0.02);
        };
        let p = o + d * h.t;
        let v = -d;
        let (albedo, gloss, refl) = match h.kind {
            Kind::Box(Surface::Cloth) => {
                // Faint woven speckle from an integer hash of the position in 2 mm cells.
                let (ix, iz) = ((p.x * 500.0).floor() as i64, (p.z * 500.0).floor() as i64);
                let mut k = (ix as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                    ^ (iz as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
                k ^= k >> 29;
                k = k.wrapping_mul(0xbf58_476d_1ce4_e5b9);
                let n = ((k >> 40) & 0xff) as f64 / 255.0;
                let base = srgb(Surface::Cloth.color());
                (base * base * (0.92 + 0.16 * n), 0.0, 0.0)
            }
            Kind::Box(s) => {
                let base = srgb(s.color());
                let gloss = if s == Surface::Wood { 0.25 } else { 0.0 };
                (base * base, gloss, 0.0)
            }
            Kind::Ball(i) => {
                let b = &self.balls[i];
                let q = (b.inv * h.n).normalize();
                let c = ball_color(b.number, q);
                (c * c, 1.0, 0.12)
            }
            Kind::Diamond => (DVec3::new(0.7, 0.68, 0.6), 0.6, 0.0),
            Kind::Floor => (DVec3::new(0.05, 0.045, 0.045), 0.0, 0.0),
        };
        let to_lamp = lamp - p;
        let dist2 = to_lamp.length_squared();
        let l = to_lamp / dist2.sqrt();
        let n_l = h.n.dot(l).max(0.0);
        let shadowed = n_l > 0.0 && self.trace(p + h.n * 1e-5, l, dist2.sqrt() - 1e-3).is_some();
        let direct = if shadowed { 0.0 } else { n_l * 3.6 / dist2 };
        // Ambient: room light from above, green light bounced from the cloth below, darkened
        // where a ball (or the ball's own table) shades the point.
        let mut occ = 1.0;
        for b in &self.balls {
            let w = b.center - p;
            let r2 = w.length_squared();
            if r2 > 1e-8 && r2 < 0.04 {
                let wn = w / r2.sqrt();
                let facing = h.n.dot(wn).max(0.0);
                occ *= 1.0 - (BALL_RADIUS * BALL_RADIUS / r2) * facing;
            }
        }
        let up = 0.5 + 0.5 * h.n.y;
        let sky = DVec3::splat(0.10) * up;
        let bounce = DVec3::new(0.01, 0.05, 0.03) * (1.0 - up);
        let mut c = albedo * (DVec3::splat(direct) + (sky + bounce) * occ);
        if gloss > 0.0 {
            let half = (l + v).normalize();
            let spec =
                h.n.dot(half)
                    .max(0.0)
                    .powi(if gloss >= 1.0 { 90 } else { 12 });
            if !shadowed {
                c += DVec3::splat(spec * gloss * 2.4 / dist2 * (0.4 + 0.6 * n_l));
            }
        }
        if refl > 0.0 {
            // Fresnel-weighted mirror of the room: dim walls, a bright lamp.
            let r = d - h.n * (2.0 * d.dot(h.n));
            let to = (lamp - p).normalize();
            let lamp_glint = (r.dot(to).max(0.0)).powi(400) * 6.0;
            let room = 0.04 + 0.12 * r.y.max(0.0) + lamp_glint;
            let fres = refl + (1.0 - refl) * (1.0 - h.n.dot(v).max(0.0)).powi(5);
            c += DVec3::splat(room * fres) * occ;
        }
        c
    }

    /// Colour of one sample (linear, before the tone curve).
    fn sample(&self, eye: DVec3, dir: DVec3, lamp: DVec3) -> DVec3 {
        self.lit(eye, dir, lamp)
    }
}

/// Render `game` as it stands now. `grid` x `grid` samples per pixel (2 is the default look),
/// the lamp is jittered over the same samples for soft shadows.
pub fn render_pool(game: &PoolGame, cam: &Camera, width: u32, height: u32, grid: u32) -> Image {
    render_view(&PoolView::new(game), cam, width, height, grid)
}

pub fn render_view(view: &PoolView, cam: &Camera, width: u32, height: u32, grid: u32) -> Image {
    let grid = grid.clamp(1, 4);
    let fwd = (cam.target - cam.eye).normalize();
    let right = fwd.cross(DVec3::Y).normalize();
    let up = right.cross(fwd);
    let aspect = f64::from(width) / f64::from(height);
    let n = f64::from(grid);
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(32);
    let rows_per = (height as usize).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (band, chunk) in rgb.chunks_mut(rows_per * width as usize * 3).enumerate() {
            s.spawn(move || {
                let y0 = (band * rows_per) as u32;
                for (ry, row) in chunk.chunks_mut(width as usize * 3).enumerate() {
                    let y = y0 + ry as u32;
                    for x in 0..width {
                        let mut acc = DVec3::ZERO;
                        for sy in 0..grid {
                            for sx in 0..grid {
                                let (fx, fy) =
                                    ((f64::from(sx) + 0.5) / n, (f64::from(sy) + 0.5) / n);
                                let u = 2.0 * (f64::from(x) + fx) / f64::from(width) - 1.0;
                                let v = 1.0 - 2.0 * (f64::from(y) + fy) / f64::from(height);
                                let dir = (fwd
                                    + right * (u * cam.tan_half_fov * aspect)
                                    + up * (v * cam.tan_half_fov))
                                    .normalize();
                                // Each sample uses another lamp position, rotated from pixel to
                                // pixel so the penumbra is dithered instead of banded.
                                let k = (sx + sy * grid + x + 3 * y) % (grid * grid);
                                let (lx, lz) = (
                                    (f64::from(k % grid) + 0.5) / n,
                                    (f64::from(k / grid) + 0.5) / n,
                                );
                                let lamp = view.lamp
                                    + DVec3::new(
                                        (lx - 0.5) * 2.0 * LAMP_SPREAD,
                                        0.0,
                                        (lz - 0.5) * 2.0 * LAMP_SPREAD,
                                    );
                                acc += view.sample(cam.eye, dir, lamp);
                            }
                        }
                        let c = acc / (n * n);
                        for k in 0..3 {
                            // Soft shoulder, then gamma 2 (sqrt keeps the curve trig- and pow-free).
                            let e = c[k] * 1.3;
                            let mapped = e / (1.0 + e * 0.55);
                            row[(x * 3) as usize + k] =
                                (mapped.clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8;
                        }
                    }
                }
            });
        }
    });
    Image { width, height, rgb }
}

/// The default view of a whole table from one end, a little above.
pub fn table_camera() -> Camera {
    Camera {
        eye: DVec3::new(0.0, 2.0, 1.45),
        target: DVec3::new(0.0, -0.1, 0.03),
        tan_half_fov: 0.44,
    }
}

/// `frames` pictures of `game`, the first now and then one every `every` steps of `shots` being
/// played (the shots may end earlier: the last picture repeats).
pub fn pool_frames(
    game: &mut PoolGame,
    shots: &[crate::pool::Shot],
    cam: &Camera,
    frames: u32,
    every: u32,
    size: (u32, u32),
    grid: u32,
) -> Result<Vec<Image>, crate::pool::PoolError> {
    let mut out = vec![render_pool(game, cam, size.0, size.1, grid)];
    let mut count = 0u32;
    let want = frames as usize;
    game.play(shots, |g| {
        count += 1;
        if count.is_multiple_of(every) && out.len() < want {
            out.push(render_pool(g, cam, size.0, size.1, grid));
        }
    })?;
    while out.len() < want {
        out.push(render_pool(game, cam, size.0, size.1, grid));
    }
    Ok(out)
}
