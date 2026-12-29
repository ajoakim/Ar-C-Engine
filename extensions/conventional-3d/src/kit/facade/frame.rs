//! The timber frame of a storey (01 section 4A): posts 0.16, rails 0.14, studs 0.10 at 0.55 m,
//! braces of one pattern per house. The plaster lies 3.5 cm behind the timber face, so the wall
//! layer's z = 0 plane is 4 cm behind the frame's face. Windows get their own posts, a head rail
//! and a sill rail, and no stud crosses them.
//!
//! Local frame: as [`super::wall`]: x along the wall, y up, z = 0 the plaster face; timbers stand
//! from z = -0.03 to z = 0.04.

use engine_sdk::Vec3;

use crate::kit::{Parts, Surface};

use super::common::{v, wood};

/// How the bays of a frame are braced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brace {
    /// Two diagonals crossing (St Andrew).
    Cross,
    /// One diagonal each way from a post (K brace).
    K,
    /// No braces.
    Plain,
}

const D: f32 = 0.07;
const Z: f32 = 0.005;

fn post(p: &mut Parts, s: Surface, x: f32, y0: f32, y1: f32, w: f32, key: u32) {
    if y1 - y0 > 0.02 {
        wood(p, s, v(x, y0, Z), v(x, y1, Z), w, D, Vec3::Z, key);
    }
}

fn rail(p: &mut Parts, s: Surface, x0: f32, x1: f32, y: f32, hgt: f32, key: u32) {
    if x1 - x0 > 0.02 {
        // Rails stand 4 mm proud of the posts, braces 4 mm behind: no two faces share a plane.
        wood(p, s, v(x0, y, Z), v(x1, y, Z), D + 0.008, hgt, Vec3::Y, key);
    }
}

/// The frame of a wall `len` by `h`: `windows` are the rectangles `(x0, y0, x1, y1)` of its
/// openings, `door` a rectangle that reaches the floor.
pub(crate) fn frame(
    p: &mut Parts,
    s: Surface,
    len: f32,
    h: f32,
    windows: &[(f32, f32, f32, f32)],
    brace: Brace,
    key: u32,
) {
    let (pw, rh) = (0.16, 0.14);
    // Plates and corner posts.
    // Everything stands 4 mm in from the wall's ends and from its top and bottom edges, so no
    // face of the frame shares a plane with the plaster's end faces.
    let e = 0.004;
    rail(p, s, e, len - e, e + rh * 0.5, rh, key);
    rail(p, s, e, len - e, h - e - rh * 0.5, rh, key + 1);
    post(p, s, e + pw * 0.5, e + rh, h - e - rh, pw, key + 2);
    post(p, s, len - e - pw * 0.5, e + rh, h - e - rh, pw, key + 3);
    // Window posts and rails; the zone of a window is where no stud passes.
    let mut zones: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (i, &(x0, y0, x1, y1)) in windows.iter().enumerate() {
        let (a, b) = (x0 - 0.2, x1 + 0.2);
        let (yh, ys) = (y1 + 0.3, y0 - 0.2);
        // Posts are cut at the rails, so each piece lies wholly inside or outside the window's rigid box.
        for (x, k0) in [(a, 10), (b, 30)] {
            let k = key + k0 + i as u32;
            post(p, s, x, e + rh, ys, 0.1, k);
            post(p, s, x, ys, yh, 0.1, k + 100);
            post(p, s, x, yh, h - e - rh, 0.1, k + 200);
        }
        rail(p, s, a, b, yh, rh, key + 50 + i as u32);
        rail(p, s, a, b, ys, rh, key + 70 + i as u32);
        zones.push((a, b, ys, yh));
    }
    // Studs every 0.55 m across the clear bays.
    let n = ((len / 0.55).round() as u32).max(2);
    for i in 1..n {
        let x = len * i as f32 / n as f32;
        let blocked = zones.iter().find(|z| x > z.0 - 0.06 && x < z.1 + 0.06);
        let near = |m: f32| {
            zones
                .iter()
                .any(|z| (x - z.0).abs() < m || (x - z.1).abs() < m)
        };
        // A stud never touches a window post (0.1 wide): 0.12 clear of its centre line.
        if near(0.12) || (blocked.is_some() && near(0.2)) {
            continue;
        }
        match blocked {
            None => post(p, s, x, e + rh, h - e - rh, 0.1, key + 100 + i),
            Some(z) => {
                post(p, s, x, z.3 + rh * 0.5, h - e - rh, 0.1, key + 100 + i);
                post(p, s, x, e + rh, z.2 - rh * 0.5, 0.1, key + 140 + i);
            }
        }
    }
    // Braces in the bays that are clear to the plates: diagonals between posts and rails.
    if brace == Brace::Plain {
        return;
    }
    let mut lines: Vec<f32> = vec![pw];
    for z in &zones {
        lines.extend([z.0, z.1]);
    }
    lines.push(len - pw);
    lines.sort_by(f32::total_cmp);
    for (bi, pair) in lines.as_chunks::<2>().0.iter().enumerate() {
        let (xa, xb) = (pair[0], pair[1]);
        if xb - xa < 0.7 {
            continue;
        }
        let (ya, yb) = (e + rh, h - e - rh);
        let mut diag = |a: (f32, f32), b: (f32, f32), k: u32| {
            wood(
                p,
                s,
                v(a.0, a.1, Z),
                v(b.0, b.1, Z),
                0.1,
                D - 0.008 - 0.008 * (k % 2) as f32,
                Vec3::Z,
                key + 200 + bi as u32 * 4 + k,
            );
        };
        match brace {
            Brace::Cross => {
                diag((xa, ya), (xb, yb), 0);
                diag((xa, yb), (xb, ya), 1);
            }
            Brace::K => {
                let ym = (ya + yb) * 0.5;
                diag((xa, ya), (xa + (xb - xa) * 0.5, ym), 0);
                diag((xa, yb), (xa + (xb - xa) * 0.5, ym), 1);
            }
            Brace::Plain => {}
        }
    }
}
