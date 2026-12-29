//! Washing (R30): garments draped over a line with a hanging crease, pegged at the shoulders; and
//! a whole line of them on a gently sagging rope.

use engine_sdk::{Quat, Vec3};

use super::skin::cloth;
use super::{GarmentKind, THICK, TILE, catenary, pick};
use crate::kit::{MeshBuilder, Parts, Surface, Terminal, hash01};

/// Radius of the line the cloth lies over (a 6 mm rope).
const LINE_R: f32 = 0.003;

/// A piece of cloth `width` wide laid over the line at its centre `x`: a back layer hanging
/// `drop_back` and a front layer hanging `drop_front`, both creased in sine folds of amplitude `amp`
/// that deepen towards the hem, the whole piece swung `tilt` radians about its top.
struct Drape {
    x: f32,
    width: f32,
    drop_front: f32,
    drop_back: f32,
    amp: f32,
    tilt: f32,
}

fn drape(m: &mut MeshBuilder, d: &Drape, phase: f32) {
    const COLS: usize = 17;
    let wave_len = (d.width / 3.0).max(0.12);
    let r = LINE_R + THICK;
    let tilt = Quat::from_rotation_z(d.tilt);
    // Rows from the back hem up, over the line, and down the front.
    let mut rows: Vec<(f32, f32, f32)> = Vec::new(); // (y, z centre, depth of the hang 0..1)
    for k in 0..=5 {
        let t = k as f32 / 5.0;
        rows.push((-d.drop_back * (1.0 - t) - 0.0, -r, 1.0 - t));
    }
    for k in 1..=3 {
        let a = std::f32::consts::PI * k as f32 / 4.0;
        rows.push((r * a.sin(), -r * a.cos(), 0.0));
    }
    for k in 0..=5 {
        let t = k as f32 / 5.0;
        rows.push((-d.drop_front * t, r, t));
    }
    let full = d.drop_front.max(d.drop_back);
    let grid: Vec<Vec<Vec3>> = rows
        .iter()
        .map(|(y, z, _)| {
            (0..COLS)
                .map(|j| {
                    // Columns run from +x to -x so that both layers face outwards.
                    let s = 1.0 - j as f32 / (COLS - 1) as f32;
                    let x = (s - 0.5) * d.width;
                    // Both layers crease together (a doubled cloth), so they never cross: the
                    // folds grow from nothing at the line to the full amplitude at the hem, and
                    // the hem ripples a little in length too.
                    let hang = (y.abs() / full).min(1.0);
                    let wave = (std::f32::consts::TAU * x / wave_len + phase).sin();
                    let dz = d.amp * wave * hang.powf(1.3);
                    let dy =
                        0.012 * hang * (std::f32::consts::TAU * x / wave_len * 1.3 + phase).sin();
                    tilt * Vec3::new(x, y + dy, z + dz) + Vec3::new(d.x, 0.0, 0.0)
                })
                .collect()
        })
        .collect();
    cloth(m, &grid, TILE, THICK);
}

/// A clothes peg astride both layers at `x`.
fn peg(p: &mut Parts, x: f32) {
    p.on(Surface::Plank).cuboid(
        Vec3::new(x - 0.007, -0.05, -0.016),
        Vec3::new(x + 0.007, 0.012, 0.016),
        1.0,
    );
}

pub fn garment(kind: GarmentKind, seed: u32) -> Parts {
    let mut p = Parts::new();
    let cloth_surface = pick(seed, 1);
    let phase = 6.0 * hash01(seed, 2);
    let surface = match kind {
        GarmentKind::Sheet | GarmentKind::Towel if hash01(seed, 3) < 0.6 => Surface::CanvasWhite,
        _ => cloth_surface,
    };
    let mut m = MeshBuilder::new();
    let m = &mut m;
    match kind {
        GarmentKind::Shirt => {
            let body = Drape {
                x: 0.0,
                width: 0.46,
                drop_front: 0.62,
                drop_back: 0.58,
                amp: 0.03,
                tilt: 0.0,
            };
            drape(m, &body, phase);
            for sx in [-1.0f32, 1.0] {
                // A sleeve hangs from the shoulder, swung outwards.
                let sleeve = Drape {
                    x: sx * 0.3,
                    width: 0.15,
                    drop_front: 0.4,
                    drop_back: 0.36,
                    amp: 0.02,
                    tilt: sx * 0.22,
                };
                drape(m, &sleeve, phase + 2.0 * sx);
            }
            for x in [-0.18, 0.18] {
                peg(&mut p, x);
            }
        }
        GarmentKind::Towel => {
            drape(
                m,
                &Drape {
                    x: 0.0,
                    width: 0.42,
                    drop_front: 0.7,
                    drop_back: 0.7,
                    amp: 0.022,
                    tilt: 0.0,
                },
                phase,
            );
            for x in [-0.15, 0.15] {
                peg(&mut p, x);
            }
        }
        GarmentKind::Sheet => {
            drape(
                m,
                &Drape {
                    x: 0.0,
                    width: 1.2,
                    drop_front: 0.95,
                    drop_back: 0.55,
                    amp: 0.04,
                    tilt: 0.0,
                },
                phase,
            );
            for x in [-0.5, 0.0, 0.5] {
                peg(&mut p, x);
            }
        }
    }
    p.on(surface).append_at(m, Vec3::ZERO);
    // It hangs from the line at its origin.
    p.hang(Vec3::ZERO, Vec3::Y);
    p
}

/// A washing line from `a` to `b`: a rope hanging 3 percent of its span, with garments spaced
/// along it, all facing the street.
#[must_use]
pub fn washing_line(a: Vec3, b: Vec3, seed: u32) -> Parts {
    let span = (b - a).length().max(1.0);
    let path = catenary(a, b, span * 0.03, 16);
    let mut p = Parts::new();
    p.on(Surface::Bark).tube(&path, LINE_R, 6, 0.1);
    let (da, db) = ((a - b).normalize_or_zero(), (b - a).normalize_or_zero());
    p.end(a, da, Some(Terminal::Finial));
    p.end(b, db, Some(Terminal::Finial));
    let flat = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let yaw = Quat::from_rotation_y((-flat.z).atan2(flat.x));
    let mut s = 0.35;
    let mut k = 0u32;
    while s < span - 0.35 {
        let kind = match (hash01(seed, k) * 3.0) as u32 {
            0 => GarmentKind::Shirt,
            1 => GarmentKind::Towel,
            _ => GarmentKind::Sheet,
        };
        let g = garment(kind, seed.wrapping_add(k * 7));
        let half = match kind {
            GarmentKind::Shirt => 0.46,
            GarmentKind::Towel => 0.25,
            GarmentKind::Sheet => 0.62,
        };
        let t = ((s + half) / span).min(1.0);
        let at = a.lerp(b, t) - Vec3::Y * (4.0 * span * 0.03 * t * (1.0 - t));
        let mut g = g;
        g.1.hangs.clear();
        p.place(&g, yaw, at);
        s += 2.0 * half + 0.12 + 0.2 * hash01(seed, 100 + k);
        k += 1;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garments_have_width_drop_and_a_crease_not_a_flat_card() {
        for (kind, w, drop) in [
            (GarmentKind::Shirt, 0.46, 0.55),
            (GarmentKind::Towel, 0.4, 0.65),
            (GarmentKind::Sheet, 1.2, 0.9),
        ] {
            let g = garment(kind, 3);
            let (lo, hi) = g.bounds();
            assert!(hi.x - lo.x >= w - 0.01, "{kind:?} {}", hi.x - lo.x);
            assert!(hi.y > 0.0 && hi.y < 0.03 && -lo.y > drop, "{kind:?} {lo:?}");
            // The crease: the hem stands 3 to 8 cm out of the plane of the line, both ways.
            assert!(
                hi.z - lo.z > 0.04 && hi.z - lo.z < 0.2,
                "{kind:?} {}",
                hi.z - lo.z
            );
        }
    }

    #[test]
    fn a_washing_line_has_garments_between_its_ends_and_sags() {
        let l = washing_line(Vec3::new(0.0, 3.0, 0.0), Vec3::new(4.0, 3.0, 0.0), 4);
        let rope = l.0[&Surface::Bark].bounds();
        assert!(3.0 - rope.0.y > 0.08 && 3.0 - rope.0.y < 0.16);
        assert!(l.triangles() > 1500);
        let (lo, hi) = l.bounds();
        assert!(lo.x > -0.05 && hi.x < 4.05);
    }
}
