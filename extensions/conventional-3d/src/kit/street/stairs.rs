//! A flight of stone stairs with worn treads (rise 0.14 to 0.18, tread 0.28 to 0.34): every tread
//! is its own slab with a bevelled nosing and a top dished by use (1 to 2 cm, deepest at the
//! middle), side cheeks of ashlar with a sloping coping, each step with its own texture window.

use engine_sdk::Vec3;

use super::super::{MeshBuilder, Parts, Surface, hash01};
use super::util::{facing_quad, prism, shift_uv, tile, v};

/// Tread depth of every step (m).
pub const TREAD: f32 = 0.30;

/// The number of steps of a flight that climbs `rise`, and the riser of each.
#[must_use]
pub fn steps_for(rise: f32) -> (u32, f32) {
    let n = (rise / 0.16).round().max(1.0) as u32;
    (n, rise / n as f32)
}

/// A flight climbing `rise` metres along +x from the foot of the first riser (x = 0, y = 0), `width`
/// wide (z, centred), between two cheek walls 0.3 m thick that stand 0.45 m above the nosings.
#[must_use]
pub fn stairs(rise: f32, width: f32) -> Parts {
    let mut out = Parts::new();
    let (n, riser) = steps_for(rise);
    let tq = tile(Surface::Quoin);
    let ta = tile(Surface::Ashlar);
    let hw = width * 0.5;
    let cols = (width / 0.12).ceil().max(2.0) as u32;
    let rows = 6u32;
    {
        let m = out.on(Surface::Quoin);
        for k in 1..=n {
            let (x0, x1) = ((k - 1) as f32 * TREAD, k as f32 * TREAD);
            let (y0, y1) = ((k - 1) as f32 * riser, k as f32 * riser);
            let from = m.vertices.len();
            let wear = 0.008 + 0.012 * hash01(5, k);
            let bev = 0.015;
            // The worn top: a grid dished across the width and along the tread.
            let top = |i: u32, j: u32| {
                let tx = i as f32 / rows as f32;
                let tz = j as f32 / cols as f32;
                let (x, z) = (x0 + bev + (TREAD - bev) * tx, -hw + width * tz);
                let across = 1.0 - (2.0 * tz - 1.0).powi(2);
                let along = (std::f32::consts::PI * tx).sin();
                v(x, y1 - wear * across * across.sqrt() * along, z)
            };
            for i in 0..rows {
                for j in 0..cols {
                    let q = [top(i, j), top(i + 1, j), top(i + 1, j + 1), top(i, j + 1)];
                    let nrm = (q[2] - q[0]).cross(q[1] - q[3]).normalize_or_zero();
                    let nrm = if nrm.y < 0.0 { -nrm } else { nrm };
                    let uv = q.map(|p| [p.x / tq, p.z / tq]);
                    facing_quad(m, q, nrm, uv);
                }
            }
            // The bevelled nosing, the riser, the back, the two ends and the underside.
            let c = [v(x0, y1 - bev, -hw), v(x0, y1 - bev, hw)];
            facing_quad(
                m,
                [c[0], c[1], v(x0 + bev, y1, hw), v(x0 + bev, y1, -hw)],
                v(
                    -std::f32::consts::FRAC_1_SQRT_2,
                    std::f32::consts::FRAC_1_SQRT_2,
                    0.0,
                ),
                [
                    [c[0].z / tq, x0 / tq],
                    [c[1].z / tq, x0 / tq],
                    [c[1].z / tq, (x0 + bev) / tq],
                    [c[0].z / tq, (x0 + bev) / tq],
                ],
            );
            m.quad(
                [
                    v(x0, y0, -hw),
                    v(x0, y0, hw),
                    v(x0, y1 - bev, hw),
                    v(x0, y1 - bev, -hw),
                ],
                tq,
            );
            m.quad(
                [v(x1, y0, hw), v(x1, y0, -hw), v(x1, y1, -hw), v(x1, y1, hw)],
                tq,
            );
            shift_uv(m, from, hash01(6, k), hash01(7, k));
        }
    }
    // Cheek walls: a sloped prism each side, with a coping slab along the slope.
    let len = n as f32 * TREAD;
    let low = 0.55;
    let slope = [[0.0, -0.35], [len, -0.35], [len, rise + low], [0.0, low]];
    for (z0, z1) in [(-hw - 0.3, -hw), (hw, hw + 0.3)] {
        prism(out.on(Surface::Ashlar), &slope, z0, z1, ta);
        let (c0, c1) = (z0 - 0.04, z1 + 0.04);
        let mut c = MeshBuilder::new();
        prism(
            &mut c,
            &[
                [0.0, low],
                [len, rise + low],
                [len, rise + low + 0.09],
                [0.0, low + 0.09],
            ],
            c0,
            c1,
            ta,
        );
        out.on(Surface::Ashlar).append_at(&c, Vec3::ZERO);
    }
    out
}
