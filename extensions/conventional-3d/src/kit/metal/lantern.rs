//! Lanterns and lamps (R15): a cage of eight iron bars with glazing, a roof and finial and a small
//! flame; hung on a bracket and chain for the wall, or seated on a fluted cast column for the
//! square's edge and the bridges.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use engine_sdk::{Quat, Vec3};

use super::bracket::{bracket, lantern_eye_z};
use super::chain::{drop_n, links};
use super::{BracketKind, LanternKind, TILE, bezier, flat_bar, wire_ring};
use crate::kit::{MeshBuilder, Parts, RoundKind, Surface};

/// Height of the glazed cage.
const H: f32 = 0.30;
/// Vertex radius of the cage at its foot and at its roof.
const R_BOTTOM: f32 = 0.105;
const R_TOP: f32 = 0.125;
/// Height of the hanging ring above the cage's foot.
const RING_Y: f32 = H + 0.216;
/// Radius of that ring.
const RING_R: f32 = 0.012;

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// An octagon of vertex radius `r` at height `y`, with faces towards the axes, running
/// counter-clockwise seen from above (the order a loft from bottom to top wants).
fn oct(y: f32, r: f32) -> Vec<Vec3> {
    (0..8)
        .map(|k| {
            let a = FRAC_PI_4 * 0.5 - FRAC_PI_4 * k as f32;
            v(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

/// The cage radius at height `y` (a lantern flares towards its roof).
fn radius_at(y: f32) -> f32 {
    R_BOTTOM + (R_TOP - R_BOTTOM) * (y / H)
}

/// The lantern body with its foot at the origin and its hanging ring at `RING_Y`.
pub(crate) fn cage() -> Parts {
    let mut p = Parts::new();
    {
        let m = p.on(Surface::Iron);
        // The foot plate and the spike under it.
        m.loft(&[oct(-0.035, 0.045), oct(0.0, 0.12)], true, TILE);
        let mut spike = MeshBuilder::new();
        spike.revolve(
            Vec3::ZERO,
            &[[0.0, -0.075], [0.014, -0.04], [0.014, -0.034]],
            8,
            TILE,
        );
        m.append_at(&spike, Vec3::ZERO);
        // Bands at the foot, the middle and the top of the glazing.
        for (y0, y1) in [(0.0, 0.014), (0.146, 0.158), (H - 0.014, H)] {
            m.loft(
                &[
                    oct(y0, radius_at(y0) + 0.004),
                    oct(y1, radius_at(y1) + 0.004),
                ],
                false,
                TILE,
            );
        }
        // Eight corner bars.
        for k in 0..8 {
            let (b, t) = (oct(0.0, R_BOTTOM)[k], oct(H, R_TOP)[k]);
            let radial = Vec3::new(b.x, 0.0, b.z).normalize();
            m.beam(b, t, 0.011, 0.011, radial, TILE);
        }
        // The roof: a flared cone, a chimney, a cap and the finial with its ring.
        m.loft(
            &[
                oct(H, R_TOP + 0.03),
                oct(H + 0.045, R_TOP - 0.005),
                oct(H + 0.105, 0.05),
                oct(H + 0.125, 0.035),
            ],
            true,
            TILE,
        );
        m.loft(&[oct(H + 0.125, 0.03), oct(H + 0.16, 0.03)], false, TILE);
        m.loft(&[oct(H + 0.16, 0.048), oct(H + 0.178, 0.02)], true, TILE);
        let mut finial = MeshBuilder::new();
        finial.revolve(
            Vec3::ZERO,
            &[
                [0.0, 0.0],
                [0.012, 0.004],
                [0.015, 0.013],
                [0.012, 0.022],
                [0.0, 0.028],
            ],
            16,
            TILE,
        );
        m.append_at(&finial, v(0.0, H + 0.178, 0.0));
        wire_ring(
            m,
            v(0.0, RING_Y, 0.0),
            (Vec3::X, Vec3::Y),
            (RING_R, RING_R),
            0.0025,
            (12, 6),
        );
        // The cup that holds the flame.
        let mut cup = MeshBuilder::new();
        cup.revolve(
            Vec3::ZERO,
            &[[0.0, 0.0], [0.03, 0.0], [0.034, 0.022], [0.0, 0.022]],
            12,
            TILE,
        );
        m.append_at(&cup, v(0.0, 0.0, 0.0));
    }
    // Glazing: eight flat panes just inside the bars.
    p.on(Surface::Glass).loft(
        &[
            oct(0.014, radius_at(0.014) - 0.006),
            oct(H - 0.014, radius_at(H - 0.014) - 0.006),
        ],
        false,
        TILE,
    );
    // The flame: a teardrop of eight sides, 5 cm tall, the only light.
    let mut flame = MeshBuilder::new();
    flame.revolve(
        Vec3::ZERO,
        &[
            [0.0, 0.024],
            [0.009, 0.03],
            [0.012, 0.04],
            [0.007, 0.056],
            [0.0, 0.07],
        ],
        8,
        TILE,
    );
    p.on(Surface::Fire).append_at(&flame, Vec3::ZERO);
    p
}

/// A cage hung by a short chain from the eye of a wall bracket.
fn wall_lantern() -> Parts {
    let mut p = bracket(BracketKind::Lantern, 0);
    let z = lantern_eye_z(0);
    // The bracket's eye ring: centre y = -(arm width / 2 + 0.011), bottom wire 0.011 lower.
    let eye_bottom = -(0.0125 + 0.011) - 0.011;
    let n = 7;
    let origin = eye_bottom + 0.0075;
    p.on(Surface::Iron)
        .append_at(&links(n).0[&Surface::Iron], v(0.0, origin, z));
    // The cage's ring top wire sits 5.5 mm above the last link's bottom wire.
    let ring_top = origin - drop_n(n) + 0.002 + 0.0055;
    let base = ring_top - RING_Y - RING_R;
    p.place_at(&cage(), v(0.0, base, z));
    p
}

/// A path in the plane x = 0 turned to point along `angle` about the vertical axis.
fn flat_scroll(m: &mut MeshBuilder, path: &[Vec3], angle: f32, at: Vec3) {
    let mut tmp = MeshBuilder::new();
    flat_bar(&mut tmp, path, 0.022, 0.008);
    m.append(&tmp, Quat::from_rotation_y(angle), at);
}

/// The post lamp: stepped base plate, fluted tapering column, capital, a crown of four scrolls and
/// a cage on top, about 3.3 m to the finial.
fn post_lamp() -> Parts {
    let mut p = Parts::new();
    {
        let m = p.on(Surface::Iron);
        // Stepped plinth.
        let steps = [
            (0.0, 0.27),
            (0.05, 0.27),
            (0.05, 0.2),
            (0.16, 0.19),
            (0.16, 0.15),
            (0.22, 0.14),
        ];
        let rings: Vec<Vec<Vec3>> = steps.iter().map(|(y, r)| oct(*y, *r)).collect();
        m.loft(&rings, true, TILE);
        // Foot moulding of the column.
        let mut root = MeshBuilder::new();
        root.revolve(
            Vec3::ZERO,
            &[
                [0.12, 0.0],
                [0.13, 0.04],
                [0.10, 0.12],
                [0.088, 0.2],
                [0.0, 0.2],
            ],
            16,
            TILE,
        );
        m.append_at(&root, v(0.0, 0.22, 0.0));
        // The fluted shaft: 16 flutes, 32 points around, tapering from 8.5 to 5 cm.
        let (y0, y1) = (0.42, 2.35);
        let taper = |y: f32| 0.085 - 0.035 * (y - y0) / (y1 - y0);
        let ring = |y: f32| -> Vec<Vec3> {
            (0..32)
                .map(|k| {
                    let a = -TAU * k as f32 / 32.0;
                    let r = taper(y) * if k % 2 == 0 { 1.0 } else { 0.9 };
                    v(r * a.cos(), y, r * a.sin())
                })
                .collect()
        };
        let rings: Vec<Vec<Vec3>> = [y0, 1.0, 1.7, y1].iter().map(|y| ring(*y)).collect();
        m.loft(&rings, false, TILE);
        // A collar mid-way and the capital.
        let mut collar = MeshBuilder::new();
        let rc = taper(1.35);
        collar.revolve(
            Vec3::ZERO,
            &[
                [rc - 0.002, -0.025],
                [rc + 0.02, -0.015],
                [rc + 0.02, 0.015],
                [rc - 0.002, 0.025],
            ],
            16,
            TILE,
        );
        m.append_at(&collar, v(0.0, 1.35, 0.0));
        let mut cap = MeshBuilder::new();
        cap.revolve(
            Vec3::ZERO,
            &[
                [taper(y1) - 0.002, 0.0],
                [0.075, 0.03],
                [0.09, 0.06],
                [0.11, 0.09],
                [0.11, 0.115],
            ],
            16,
            TILE,
        );
        m.append_at(&cap, v(0.0, y1, 0.0));
        // The platform the cage stands on.
        m.loft(&[oct(y1 + 0.115, 0.15), oct(y1 + 0.16, 0.15)], true, TILE);
        // The crown: four S-scrolls from the capital out under the platform edge.
        let path = bezier(
            [
                v(0.0, y1 + 0.095, 0.1),
                v(0.0, y1 + 0.03, 0.17),
                v(0.0, y1 + 0.04, 0.215),
                v(0.0, y1 + 0.12, 0.16),
            ],
            12,
        );
        for k in 0..4 {
            flat_scroll(m, &path, k as f32 * PI * 0.5, Vec3::ZERO);
        }
    }
    p.round(RoundKind::LampColumn, 16);
    let k = 1.35;
    p.place_at(&cage().scaled(k), v(0.0, 2.35 + 0.17, 0.0));
    p.hang(Vec3::ZERO, -Vec3::Y);
    p
}

pub fn lantern(kind: LanternKind) -> Parts {
    match kind {
        LanternKind::Wall => wall_lantern(),
        LanternKind::Post => post_lamp(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cage_has_eight_bars_glazing_and_a_small_flame() {
        let c = cage();
        let (lo, hi) = c.bounds();
        assert!(hi.y - lo.y > 0.5 && hi.y - lo.y < 0.65, "{}", hi.y - lo.y);
        assert!(hi.x - lo.x < 0.35);
        let glass = &c.0[&Surface::Glass];
        // Eight panes, two triangles each, none of them facing inwards.
        assert_eq!(glass.triangles(), 16);
        for q in &glass.vertices {
            let n = Vec3::from(q.normal);
            let r = Vec3::new(q.position[0], 0.0, q.position[2]);
            assert!(n.dot(r) > 0.0, "a pane faces inwards");
        }
        let (flo, fhi) = c.0[&Surface::Fire].bounds();
        assert!((fhi - flo).max_element() < 0.1);
    }

    #[test]
    fn the_wall_lantern_hangs_below_its_arm_on_a_chain() {
        let w = lantern(LanternKind::Wall);
        let (lo, hi) = w.bounds();
        assert!(hi.y > 0.0 && hi.y < 0.04, "the arm is the top: {}", hi.y);
        assert!(lo.y < -0.6 && lo.y > -0.9, "{}", lo.y);
        assert!(hi.z < 0.65 && lo.z > -0.03);
        assert!(w.triangles() < 6000, "{}", w.triangles());
    }

    #[test]
    fn the_post_lamp_stands_on_the_ground_and_is_a_few_metres_tall() {
        let p = lantern(LanternKind::Post);
        let (lo, hi) = p.bounds();
        assert!(lo.y.abs() < 0.01, "the plinth is on the ground: {}", lo.y);
        assert!(hi.y > 3.1 && hi.y < 3.6, "{}", hi.y);
        // A base plate of half a metre and a lantern of a third of a metre.
        assert!(hi.x - lo.x > 0.45 && hi.x - lo.x < 0.6);
        assert!(p.1.rounds[0].segments >= 16);
    }
}
