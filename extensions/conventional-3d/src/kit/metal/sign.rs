//! The hanging sign (R13, R29): a scrolled bracket, two chains threading eye rings, and an oak board
//! 3 cm thick with a bevelled edge and a raised painted panel on both faces.
//!
//! The painted panels are `Surface::SignBoard` and map the whole of one emblem cell (u and v from 0
//! to 1, isotropic to within 20 percent, 0.54 x 0.64 m): the material that draws them shows
//! `texgen::emblems::render_cell(emblem)`. The back is the same painting, read the right way round.

use engine_sdk::{Quat, Vec3};

use super::bracket::{SIGN_EYES, bracket};
use super::chain::{drop_n, links};
use super::{BracketKind, wire_ring};
use crate::kit::{Emblem, MeshBuilder, Parts, Surface};

/// Chain links (odd, so the last link lies in the plane that threads the board's rings).
const LINKS: u32 = 17;
/// Board size across (along the arm) and down.
pub(crate) const BOARD: (f32, f32) = (0.6, 0.7);
/// Half the board thickness.
const HALF_T: f32 = 0.015;
/// How far the painted panel stands proud of the board face, and its inset from the board edge.
const RAISE: f32 = 0.006;
const INSET: f32 = 0.03;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// A quad whose front looks along `out`, as two triangles with planar (isotropic) UVs.
fn quad_out(m: &mut MeshBuilder, q: [Vec3; 4], out: Vec3) {
    let n = (q[1] - q[0]).cross(q[3] - q[0]);
    let q = if n.dot(out) >= 0.0 {
        q
    } else {
        [q[0], q[3], q[2], q[1]]
    };
    m.tri([q[0], q[1], q[2]], 1.0);
    m.tri([q[0], q[2], q[3]], 1.0);
}

pub fn sign(emblem: Emblem, seed: u32) -> Parts {
    let mut p = bracket(BracketKind::Sign, seed);
    // The eye rings under the arm have their bottom wire at y = -(0.0125 + 0.011 + 0.011).
    let origin = -(0.0125 + 0.011 + 0.011) + 0.0075;
    let chain = links(LINKS);
    for z in SIGN_EYES {
        p.on(Surface::Iron)
            .append_at(&chain.0[&Surface::Iron], v(0.0, origin, z));
    }
    // The eyelets of the board: their top wire passes through the last link.
    let ring_r = 0.011;
    let ring_top = origin - drop_n(LINKS) + 0.002 + 0.0055;
    let ring_c = ring_top - ring_r;
    let top = ring_c - ring_r + 0.002;
    for z in SIGN_EYES {
        wire_ring(
            p.on(Surface::Iron),
            v(0.0, ring_c, z),
            (Vec3::X, Vec3::Y),
            (ring_r, ring_r),
            0.0025,
            (12, 6),
        );
    }
    let (w, h) = (BOARD.0 * 0.5, BOARD.1 * 0.5);
    let (zc, yc) = (0.5 * (SIGN_EYES[0] + SIGN_EYES[1]), top - h);
    // The oak board: a chamfered rectangle extruded along x.
    let c = 0.012;
    let profile = [
        [-w + c, -h],
        [w - c, -h],
        [w, -h + c],
        [w, h - c],
        [w - c, h],
        [-w + c, h],
        [-w, h - c],
        [-w, -h + c],
    ];
    let mut board = MeshBuilder::new();
    board.extrude(&profile, -HALF_T, HALF_T, 1.0);
    p.on(Surface::Plank).append(
        &board,
        Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
        v(0.0, yc, zc),
    );
    // The painted panels and their bevels, one each side.
    let (pw, ph) = (w - INSET, h - INSET);
    let (y0, y1, z0, z1) = (yc - ph, yc + ph, zc - pw, zc + pw);
    let [cu0, cv0, cu1, cv1] = crate::texgen::emblems::cell_uv(emblem);
    for sx in [1.0f32, -1.0] {
        let x_face = sx * (HALF_T + RAISE);
        let uv = |zq: f32, yq: f32| {
            // Seen from outside: left to right is +z to -z on the +x face, -z to +z on the -x face.
            let u = if sx > 0.0 { z1 - zq } else { zq - z0 } / (2.0 * pw);
            let v = (y1 - yq) / (2.0 * ph);
            [cu0 + u * (cu1 - cu0), cv0 + v * (cv1 - cv0)]
        };
        let corners = [(z0, y0), (z0, y1), (z1, y1), (z1, y0)];
        let pts = corners.map(|(zq, yq)| v(x_face, yq, zq));
        let (n, q) = if sx > 0.0 {
            // (y0,z0) (y1,z0) (y1,z1) (y0,z1): ab = +y, ad = +z, normal +x.
            (Vec3::X, pts)
        } else {
            // Reverse the order so the normal is -x.
            (-Vec3::X, [pts[0], pts[3], pts[2], pts[1]])
        };
        let tex = |q: [Vec3; 4]| q.map(|pt| uv(pt.z, pt.y));
        p.on(Surface::SignBoard).quad_uv(q, n, tex(q));
        // The bevel: 5 mm out from the panel edge down to the board face.
        let step = 0.004;
        let ring_out = |dy: f32, dz: f32, x: f32| {
            [
                v(x, y0 - dy, z0 - dz),
                v(x, y1 + dy, z0 - dz),
                v(x, y1 + dy, z1 + dz),
                v(x, y0 - dy, z1 + dz),
            ]
        };
        let (a, b) = (
            ring_out(0.0, 0.0, x_face),
            ring_out(step, step, sx * HALF_T),
        );
        for k in 0..4 {
            let j = (k + 1) % 4;
            let out = (a[k] + a[j]) * 0.5 - v(x_face, yc, zc);
            quad_out(
                p.on(Surface::Plank),
                [a[k], a[j], b[j], b[k]],
                v(sx * 0.7, 0.0, 0.0) + out.normalize_or_zero() * 0.7,
            );
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_hangs_from_two_chains_and_is_three_centimetres_thick() {
        let p = sign(Emblem::Key, 1);
        let board = {
            let mut b = Parts::new();
            b.on(Surface::Plank)
                .append_at(&p.0[&Surface::Plank], Vec3::ZERO);
            b.on(Surface::SignBoard)
                .append_at(&p.0[&Surface::SignBoard], Vec3::ZERO);
            b
        };
        let (lo, hi) = board.bounds();
        // 0.6 wide, 0.7 tall, 3 cm of oak and 6 mm of painted panel each side.
        assert!((hi.z - lo.z - BOARD.0).abs() < 0.02, "{}", hi.z - lo.z);
        assert!(hi.y - lo.y > BOARD.1 - 0.02 && hi.y - lo.y < BOARD.1 + 0.2);
        assert!((hi.x - lo.x - 2.0 * (HALF_T + RAISE)).abs() < 0.005);
        // Chains and eyes: the board's top is about a third of a metre under the arm.
        assert!(hi.y > -0.5 && hi.y < -0.3, "{}", hi.y);
        assert!(p.triangles() < 9000, "{}", p.triangles());
    }

    #[test]
    fn the_painted_front_faces_outwards_and_the_back_does_not_mirror() {
        let p = sign(Emblem::Fish, 2);
        let m = &p.0[&Surface::SignBoard];
        assert_eq!(m.triangles(), 4);
        for q in m.indices.as_chunks::<3>().0 {
            let t = q.map(|i| Vec3::from(m.vertices[i as usize].position));
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            let side = t[0].x.signum();
            assert!(n.x * side > 0.0, "a painted face looks into the board");
        }
        // On each side u grows to the viewer's right: towards -z on the +x face, +z on the -x face.
        for v in &m.vertices {
            let (u, side) = (v.uv[0], v.position[0].signum());
            let z = v.position[2];
            let mid = 0.5 * (SIGN_EYES[0] + SIGN_EYES[1]);
            if u > 0.99 {
                assert!(if side > 0.0 { z < mid } else { z > mid });
            }
        }
    }
}
