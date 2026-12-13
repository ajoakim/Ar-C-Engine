//! Headless PNG rendering of a physics scene from `DebugDraw` data (ADR-0074).
//!
//! A small CPU ray tracer over the debug primitives (spheres, oriented boxes, planes) with one
//! directional light, hard shadows and 2x2 supersampling, plus lines and contact markers
//! projected on top. It needs no GPU and depends only on `physics-core` and `png`, so it runs in
//! CI everywhere and respects the rule that extension families do not depend on each other.

pub mod cue;
pub mod live;
pub mod looks;
pub mod play;
pub mod pool;
pub mod pool_render;
pub mod predict;
pub mod replay;

use physics_core::{DQuat, DVec3, DebugDraw, DebugLine};
use std::io;
use std::path::Path;

/// 8-bit RGB image, row-major from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub eye: DVec3,
    pub target: DVec3,
    /// Vertical field of view in radians is `2 * atan(tan_half_fov)`; stored as the tangent so no
    /// trigonometry is needed.
    pub tan_half_fov: f64,
}

const LIGHT: DVec3 = DVec3::new(-0.45, 0.8, 0.4);
const EPS: f64 = 1e-6;

struct Hit {
    t: f64,
    normal: DVec3,
    color: [u8; 3],
    checker: bool,
}

pub(crate) fn ray_sphere(o: DVec3, d: DVec3, c: DVec3, r: f64) -> Option<(f64, DVec3)> {
    let m = o - c;
    let b = m.dot(d);
    let disc = b * b - (m.length_squared() - r * r);
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > EPS).then(|| (t, (o + d * t - c) / r))
}

pub(crate) fn ray_box(o: DVec3, d: DVec3, c: DVec3, q: DQuat, h: DVec3) -> Option<(f64, DVec3)> {
    let inv = q.inverse();
    let (lo, ld) = (inv * (o - c), inv * d);
    let (mut t0, mut t1, mut n0) = (f64::NEG_INFINITY, f64::INFINITY, DVec3::ZERO);
    for i in 0..3 {
        if ld[i].abs() < 1e-12 {
            if lo[i].abs() > h[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((-h[i] - lo[i]) / ld[i], (h[i] - lo[i]) / ld[i]);
        let (near, far) = (a.min(b), a.max(b));
        if near > t0 {
            t0 = near;
            n0 = DVec3::ZERO;
            n0[i] = if a < b { -1.0 } else { 1.0 };
        }
        t1 = t1.min(far);
    }
    (t0 <= t1 && t0 > EPS).then(|| (t0, q * n0))
}

fn nearest(draw: &DebugDraw, o: DVec3, d: DVec3) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    let mut take = |t: f64, normal: DVec3, color: [u8; 3], checker: bool| {
        if best.as_ref().is_none_or(|b| t < b.t) {
            best = Some(Hit {
                t,
                normal,
                color,
                checker,
            });
        }
    };
    for s in &draw.spheres {
        if let Some((t, n)) = ray_sphere(o, d, s.center, s.radius) {
            take(t, n, s.color, false);
        }
    }
    for b in &draw.boxes {
        if let Some((t, n)) = ray_box(o, d, b.center, b.orientation, b.half_extents) {
            take(t, n, b.color, false);
        }
    }
    for p in &draw.planes {
        let denom = d.dot(p.normal);
        if denom < -1e-9 {
            let t = (p.point - o).dot(p.normal) / denom;
            if t > EPS {
                take(t, p.normal, p.color, true);
            }
        }
    }
    best
}

fn shade(draw: &DebugDraw, o: DVec3, d: DVec3) -> DVec3 {
    let sky = |d: DVec3| {
        DVec3::new(0.55, 0.70, 0.90)
            .lerp(DVec3::new(0.85, 0.90, 0.97), (1.0 - d.y.max(0.0)).min(1.0))
    };
    let Some(h) = nearest(draw, o, d) else {
        return sky(d);
    };
    let p = o + d * h.t;
    let l = LIGHT.normalize();
    let mut albedo = DVec3::new(
        f64::from(h.color[0]),
        f64::from(h.color[1]),
        f64::from(h.color[2]),
    ) / 255.0;
    if h.checker {
        // Checker floor in metres, fading into the sky toward the horizon.
        let odd = (p.x.floor() + p.z.floor()).rem_euclid(2.0) < 1.0;
        albedo *= if odd { 0.95 } else { 0.62 };
    }
    let lit = if nearest(draw, p + h.normal * 1e-4, l).is_some() {
        0.0
    } else {
        h.normal.dot(l).max(0.0)
    };
    let mut c = albedo * (0.30 + 0.70 * lit);
    if !h.checker {
        let half = (l - d).normalize();
        c += DVec3::splat(0.25 * h.normal.dot(half).max(0.0).powi(24) * lit);
    } else {
        c = c.lerp(sky(d), (h.t / 60.0).min(1.0));
    }
    c
}

/// Render `draw` with a pinhole camera (y up).
pub fn render(draw: &DebugDraw, cam: &Camera, width: u32, height: u32) -> Image {
    let fwd = (cam.target - cam.eye).normalize();
    let right = fwd.cross(DVec3::Y).normalize();
    let up = right.cross(fwd);
    let aspect = f64::from(width) / f64::from(height);
    let dir = |u: f64, v: f64| {
        (fwd + right * (u * cam.tan_half_fov * aspect) + up * (v * cam.tan_half_fov)).normalize()
    };
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for y in 0..height {
        for x in 0..width {
            let mut acc = DVec3::ZERO;
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let u = 2.0 * (f64::from(x) + sx) / f64::from(width) - 1.0;
                let v = 1.0 - 2.0 * (f64::from(y) + sy) / f64::from(height);
                acc += shade(draw, cam.eye, dir(u, v));
            }
            let px = ((y * width + x) * 3) as usize;
            for k in 0..3 {
                // Gamma 2 (sqrt) keeps the tone curve trig- and pow-free.
                rgb[px + k] = ((acc[k] / 4.0).clamp(0.0, 1.0).sqrt() * 255.0 + 0.5) as u8;
            }
        }
    }
    let mut img = Image { width, height, rgb };
    let project = |p: DVec3| -> Option<(f64, f64)> {
        let r = p - cam.eye;
        let z = r.dot(fwd);
        (z > 1e-3).then(|| {
            let u = r.dot(right) / (z * cam.tan_half_fov * aspect);
            let v = r.dot(up) / (z * cam.tan_half_fov);
            (
                (u + 1.0) * 0.5 * f64::from(width),
                (1.0 - v) * 0.5 * f64::from(height),
            )
        })
    };
    for l in &draw.lines {
        if let (Some(a), Some(b)) = (project(l.a), project(l.b)) {
            img.line(a, b, l.color);
        }
    }
    for pt in &draw.points {
        if let (Some(a), Some(b)) = (
            project(pt.position),
            project(pt.position + pt.normal * 0.15),
        ) {
            img.line(a, b, pt.color);
            img.dot(a, 4, pt.color);
        }
    }
    img
}

impl Image {
    fn set(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x >= 0 && y >= 0 && x < i64::from(self.width) && y < i64::from(self.height) {
            let i = ((y as u32 * self.width + x as u32) * 3) as usize;
            self.rgb[i..i + 3].copy_from_slice(&c);
        }
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64), c: [u8; 3]) {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as u32).clamp(1, 4000);
        for i in 0..=n {
            let t = f64::from(i) / f64::from(n);
            self.set(
                (a.0 + (b.0 - a.0) * t) as i64,
                (a.1 + (b.1 - a.1) * t) as i64,
                c,
            );
        }
    }

    fn dot(&mut self, p: (f64, f64), r: i64, c: [u8; 3]) {
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    self.set(p.0 as i64 + dx, p.1 as i64 + dy, c);
                }
            }
        }
    }

    /// Tile `frames` (all the same size) into a grid with `cols` columns and a 4 px gutter.
    pub fn sheet(frames: &[Image], cols: u32) -> Image {
        let (w, h) = (frames[0].width, frames[0].height);
        let rows = (frames.len() as u32).div_ceil(cols);
        let (sw, sh) = (cols * w + (cols + 1) * 4, rows * h + (rows + 1) * 4);
        let mut out = Image {
            width: sw,
            height: sh,
            rgb: vec![20; (sw * sh * 3) as usize],
        };
        for (i, f) in frames.iter().enumerate() {
            let (cx, cy) = (i as u32 % cols, i as u32 / cols);
            let (x0, y0) = (4 + cx * (w + 4), 4 + cy * (h + 4));
            for y in 0..h {
                let src = (y * w * 3) as usize;
                let dst = (((y0 + y) * sw + x0) * 3) as usize;
                out.rgb[dst..dst + (w * 3) as usize]
                    .copy_from_slice(&f.rgb[src..src + (w * 3) as usize]);
            }
        }
        out
    }

    pub fn write_png(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut enc = png::Encoder::new(
            io::BufWriter::new(std::fs::File::create(path)?),
            self.width,
            self.height,
        );
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(&self.rgb))
            .map_err(io::Error::other)
    }
}

/// The falling-ball scene of Phase 58: a ball dropped from 4 m onto a floor plane, `frames`
/// images taken `every` steps apart.
pub fn falling_ball_frames(frames: u32, every: u32, width: u32, height: u32) -> Vec<Image> {
    use physics_core::{BodyDesc, Shape, World, WorldConfig};
    let mut w = World::new(WorldConfig::default());
    w.add(BodyDesc::fixed(Shape::Plane, DVec3::ZERO))
        .expect("plane");
    w.add(BodyDesc::dynamic(
        Shape::Sphere { radius: 0.3 },
        1.0,
        DVec3::new(0.0, 3.0, 0.0),
    ))
    .expect("ball");
    let cam = Camera {
        eye: DVec3::new(0.0, 1.6, 7.0),
        target: DVec3::new(0.0, 1.5, 0.0),
        tan_half_fov: 0.42,
    };
    (0..frames)
        .map(|_| {
            let mut draw = w.debug_draw();
            // One-metre height ruler left of the drop.
            let (x, z) = (-1.0, 0.0);
            let ink = [40, 40, 60];
            draw.lines.push(DebugLine {
                a: DVec3::new(x, 0.0, z),
                b: DVec3::new(x, 3.0, z),
                color: ink,
            });
            for m in 0..=3 {
                let y = f64::from(m);
                draw.lines.push(DebugLine {
                    a: DVec3::new(x, y, z),
                    b: DVec3::new(x + 0.25, y, z),
                    color: ink,
                });
            }
            let img = render(&draw, &cam, width, height);
            for _ in 0..every {
                w.step();
            }
            img
        })
        .collect()
}

/// The collision scene of Phase 59: shapes in contact with their manifolds drawn as yellow points
/// and normals, a ray cast (blue line, hit normal) and a sphere sweep (green path, pale ghost at
/// the time of impact), all produced by the `World` queries themselves.
pub fn collision_scene(width: u32, height: u32) -> Image {
    use physics_core::{BodyDesc, DQuat, DebugPoint, DebugSphere, Ray, Shape, World, WorldConfig};
    let mut w = World::new(WorldConfig::default());
    let add = |w: &mut World, d: BodyDesc| w.add(d).expect("body");
    add(&mut w, BodyDesc::fixed(Shape::Plane, DVec3::ZERO));
    let slab = Shape::Box {
        half_extents: DVec3::new(0.5, 0.3, 0.5),
    };
    add(
        &mut w,
        BodyDesc::dynamic(slab, 4.0, DVec3::new(-1.6, 0.28, 0.0)),
    );
    let mut top = BodyDesc::dynamic(
        Shape::Box {
            half_extents: DVec3::new(0.35, 0.25, 0.35),
        },
        1.0,
        DVec3::new(-1.6, 0.8, 0.0),
    );
    top.orientation = DQuat::from_rotation_y(0.5);
    add(&mut w, top);
    let ball = Shape::Sphere { radius: 0.4 };
    add(
        &mut w,
        BodyDesc::dynamic(ball, 1.0, DVec3::new(0.2, 0.38, 0.0)),
    );
    add(
        &mut w,
        BodyDesc::dynamic(ball, 1.0, DVec3::new(0.85, 0.45, 0.3)),
    );
    add(
        &mut w,
        BodyDesc::fixed(
            Shape::Box {
                half_extents: DVec3::new(1.2, 0.12, 0.03),
            },
            DVec3::new(1.0, 0.12, -1.6),
        ),
    );
    let mut draw = w.debug_draw();
    let origin = DVec3::new(2.8, 1.5, 1.9);
    let ray = Ray {
        origin,
        dir: (DVec3::new(0.9, 0.45, 0.3) - origin).normalize(),
    };
    if let Some(h) = w.raycast(&ray, 50.0) {
        draw.lines.push(DebugLine {
            a: origin,
            b: h.point,
            color: [40, 90, 220],
        });
        draw.points.push(DebugPoint {
            position: h.point,
            normal: h.normal,
            color: [40, 90, 220],
        });
    }
    let (r, from, disp) = (0.15, DVec3::new(1.8, 0.2, 0.8), DVec3::new(0.0, 0.0, -3.0));
    draw.lines.push(DebugLine {
        a: from,
        b: from + disp,
        color: [30, 150, 70],
    });
    if let Some((_, hit)) = w.sweep_sphere(r, from, disp, None) {
        draw.spheres.push(DebugSphere {
            center: from + disp * hit.t,
            radius: r,
            color: [150, 230, 170],
        });
        draw.points.push(DebugPoint {
            position: hit.point,
            normal: -hit.normal,
            color: [30, 150, 70],
        });
    }
    draw.spheres.push(DebugSphere {
        center: from,
        radius: r,
        color: [60, 170, 90],
    });
    let cam = Camera {
        eye: DVec3::new(0.7, 2.0, 3.9),
        target: DVec3::new(0.1, 0.3, -0.3),
        tan_half_fov: 0.5,
    };
    render(&draw, &cam, width, height)
}

/// Material table of the bouncing-balls scene (RON, as a game would ship it).
pub const BOUNCING_MATERIALS: &str = r#"(
    materials: ["table", "rubber", "glass", "steel", "wood", "clay"],
    default: (static_friction: 0.5, kinetic_friction: 0.4, restitution: 0.3, restitution_fast: 0.3),
    pairs: [
        (a: "rubber", b: "table", props: (static_friction: 0.9, kinetic_friction: 0.8, restitution: 0.9, restitution_fast: 0.7, restitution_speed: 4.0)),
        (a: "glass", b: "table", props: (static_friction: 0.4, kinetic_friction: 0.3, restitution: 0.78, restitution_fast: 0.6, restitution_speed: 4.0)),
        (a: "steel", b: "table", props: (static_friction: 0.35, kinetic_friction: 0.3, restitution: 0.62, restitution_fast: 0.5, restitution_speed: 4.0)),
        (a: "wood", b: "table", props: (static_friction: 0.55, kinetic_friction: 0.45, restitution: 0.5, restitution_fast: 0.4, restitution_speed: 4.0)),
        (a: "clay", b: "table", props: (static_friction: 0.8, kinetic_friction: 0.7, restitution: 0.03, restitution_fast: 0.0, restitution_speed: 4.0)),
    ],
)"#;

/// Display colour per material of `BOUNCING_MATERIALS`, in table order.
const BOUNCING_COLORS: [[u8; 3]; 6] = [
    [95, 105, 160],
    [225, 70, 60],
    [90, 200, 220],
    [150, 160, 175],
    [150, 100, 55],
    [215, 185, 130],
];

/// The bouncing-balls world: a table slab with a low rim, and five balls of five materials
/// dropped from the same height side by side; the glass ball is also thrown sideways.
pub fn bouncing_balls_world() -> (physics_core::World, Vec<[u8; 3]>) {
    use physics_core::{BodyDesc, MaterialId, MaterialTable, Shape, World, WorldConfig};
    let mut w = World::new(WorldConfig::default());
    w.set_materials(MaterialTable::from_ron(BOUNCING_MATERIALS).expect("table"))
        .expect("materials");
    let boxed = |half: DVec3, at: DVec3| BodyDesc::fixed(Shape::Box { half_extents: half }, at);
    let mut colors = vec![BOUNCING_COLORS[0]];
    w.add(boxed(DVec3::new(2.6, 0.2, 1.2), DVec3::new(0.0, -0.2, 0.0)))
        .expect("table");
    for (half, at) in [
        (DVec3::new(2.6, 0.08, 0.06), DVec3::new(0.0, 0.08, -1.14)),
        (DVec3::new(2.6, 0.08, 0.06), DVec3::new(0.0, 0.08, 1.14)),
        (DVec3::new(0.06, 0.08, 1.2), DVec3::new(-2.54, 0.08, 0.0)),
        (DVec3::new(0.06, 0.08, 1.2), DVec3::new(2.54, 0.08, 0.0)),
    ] {
        w.add(boxed(half, at)).expect("rim");
        colors.push(BOUNCING_COLORS[0]);
    }
    for (i, material) in (1..=5u16).enumerate() {
        let x = -1.6 + 0.8 * i as f64;
        let mut d = BodyDesc::dynamic(
            Shape::Sphere { radius: 0.22 },
            1.0,
            DVec3::new(x, 1.8, 0.05 * i as f64),
        );
        d.material = MaterialId(material);
        if material == 2 {
            d.linear_velocity = DVec3::new(0.0, 0.0, 0.6);
            d.angular_velocity = DVec3::new(0.0, 0.0, 4.0);
        }
        w.add(d).expect("ball");
        colors.push(BOUNCING_COLORS[usize::from(material)]);
    }
    (w, colors)
}

/// Draw `w` with the body colours (sphere and box colours follow body order).
fn colored_draw(w: &physics_core::World, colors: &[[u8; 3]]) -> DebugDraw {
    use physics_core::Shape;
    let mut d = w.debug_draw();
    let (mut s, mut b) = (0, 0);
    for (body, &c) in w.bodies().iter().zip(colors) {
        match body.shape {
            Shape::Sphere { .. } => {
                d.spheres[s].color = c;
                s += 1;
            }
            Shape::Box { .. } => {
                d.boxes[b].color = c;
                b += 1;
            }
            Shape::Plane => {}
        }
    }
    d.points.clear();
    d
}

/// The bouncing-balls scene as `frames` images taken `every` steps apart.
pub fn bouncing_balls_frames(frames: u32, every: u32, width: u32, height: u32) -> Vec<Image> {
    let (mut w, colors) = bouncing_balls_world();
    let cam = Camera {
        eye: DVec3::new(0.0, 1.7, 5.0),
        target: DVec3::new(0.0, 0.8, 0.0),
        tan_half_fov: 0.38,
    };
    (0..frames)
        .map(|_| {
            let img = render(&colored_draw(&w, &colors), &cam, width, height);
            for _ in 0..every {
                w.step();
            }
            img
        })
        .collect()
}
