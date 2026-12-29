//! Forged brackets (R13) and door hardware (R14): flat bar bent flat into scrolls, riveted heads,
//! two fixings per bracket; strap hinges with a flared end, ring or latch handle, keyhole plate.

use std::f32::consts::FRAC_PI_2;

use engine_sdk::{Quat, Vec3};

use super::drain::{gutter_hanger, pipe_clip};
use super::{
    BracketKind, HardwareKind, TILE, bezier, finial, flat_bar, rivet, spiral, wall_plate, wire_ring,
};
use crate::kit::{MeshBuilder, Parts, Surface, hash01};

/// Where the chains of a sign hang from the arm (z, metres out of the wall).
pub(crate) const SIGN_EYES: [f32; 2] = [0.35, 0.85];
/// Bar of the arm: 25 mm across the plane, 7 mm thick (R13 band 3 x 12 to 6 x 20 mm, scaled up
/// for a heavy sign bracket).
const ARM: (f32, f32) = (0.025, 0.008);
/// Height of the centre line of a bar hung from the underside of the arm.
const YE: f32 = -(0.025 * 0.5 + 0.02 * 0.5);
/// A lighter bar for braces and scrolls.
const BAR: (f32, f32) = (0.02, 0.006);

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Eye rings under the arm at each `z`, lying in the x-y plane so a link in the y-z plane threads
/// them. Returns the centre height of the rings.
fn eyes(p: &mut Parts, zs: &[f32]) -> f32 {
    let r = 0.011;
    let y = -ARM.0 * 0.5 - r;
    for z in zs {
        wire_ring(
            p.on(Surface::Iron),
            v(0.0, y, *z),
            (Vec3::X, Vec3::Y),
            (r, r),
            0.0025,
            (12, 6),
        );
    }
    y
}

/// The arm: from the plate at the wall straight out to `zc`, then curled down into a scroll of
/// `turns` turns, with a finial ball at the inner end of the curl.
fn arm_with_curl(p: &mut Parts, zc: f32, curl: f32, turns: f32) {
    let mut path = vec![v(0.0, 0.0, 0.0), v(0.0, 0.0, zc * 0.5)];
    let sp = spiral(0.0, (-curl, zc), (curl, curl * 0.22), FRAC_PI_2, -turns, 32);
    path.extend_from_slice(&sp);
    flat_bar(p.on(Surface::Iron), &path, ARM.0, ARM.1);
    let end = sp[sp.len() - 1];
    let before = sp[sp.len() - 2];
    finial(p, end, (end - before).normalize(), 0.011);
}

/// The sign bracket: arm with an end scroll, a swept brace from the lower plate, a scroll in the
/// corner, two plates with rivets and two eyes.
fn sign_bracket(seed: u32) -> Parts {
    let mut p = Parts::new();
    let zc = 0.86 + 0.1 * hash01(seed, 1);
    arm_with_curl(&mut p, zc, 0.085, 1.0 + 0.3 * hash01(seed, 2));
    // The brace, bowed a little, joins the arm from underneath.
    let drop = 0.60;
    let bow = 0.1 * hash01(seed, 3);
    let brace = bezier(
        [
            v(0.0, -drop, 0.0),
            v(0.0, -drop * 0.55, 0.25 + bow),
            v(0.0, YE, zc * 0.9 - 0.25),
            v(0.0, YE, zc * 0.9),
        ],
        14,
    );
    flat_bar(p.on(Surface::Iron), &brace, BAR.0, BAR.1);
    // A scroll in the corner between the wall, the arm and the brace, hanging from the arm.
    let r0 = 0.1;
    let sp = spiral(0.0, (YE - r0, 0.2), (r0, 0.028), FRAC_PI_2, 1.2, 32);
    flat_bar(p.on(Surface::Iron), &sp, BAR.0, BAR.1);
    let end = sp[sp.len() - 1];
    finial(&mut p, end, (end - sp[sp.len() - 2]).normalize(), 0.009);
    wall_plate(&mut p, v(0.0, 0.0, 0.0), 0.04);
    wall_plate(&mut p, v(0.0, -drop, 0.0), 0.04);
    eyes(&mut p, &SIGN_EYES);
    p
}

/// A lighter arm for a lantern: plate, bowed brace, an end curl and one eye.
fn lantern_bracket(seed: u32) -> Parts {
    let mut p = Parts::new();
    let zc = 0.48 + 0.06 * hash01(seed, 1);
    arm_with_curl(&mut p, zc, 0.06, 1.0);
    let drop = 0.34;
    let brace = bezier(
        [
            v(0.0, -drop, 0.0),
            v(0.0, -drop * 0.6, 0.12),
            v(0.0, YE, zc * 0.85 - 0.2),
            v(0.0, YE, zc * 0.85),
        ],
        12,
    );
    flat_bar(p.on(Surface::Iron), &brace, BAR.0, BAR.1);
    wall_plate(&mut p, v(0.0, 0.0, 0.0), 0.035);
    wall_plate(&mut p, v(0.0, -drop, 0.0), 0.035);
    eyes(&mut p, &[zc * 0.78]);
    p
}

/// The z of the lantern's hanging eye on [`BracketKind::Lantern`].
pub(crate) fn lantern_eye_z(seed: u32) -> f32 {
    (0.48 + 0.06 * hash01(seed, 1)) * 0.78
}

pub fn bracket(kind: BracketKind, seed: u32) -> Parts {
    match kind {
        BracketKind::Sign => sign_bracket(seed),
        BracketKind::Lantern => lantern_bracket(seed),
        BracketKind::PipeClip => {
            let mut p = Parts::new();
            pipe_clip(&mut p, 0.0);
            p
        }
        BracketKind::GutterHanger => {
            let mut p = Parts::new();
            gutter_hanger(&mut p, 0.0);
            p
        }
    }
}

/// A strap hinge on the leaf's face at height `yc`: tapered bar, flared spade end, knuckle at the
/// hinge edge, studs along it.
fn strap(p: &mut Parts, yc: f32) {
    let m = p.on(Surface::Iron);
    let t = 0.007;
    m.extrude(
        &[
            [0.0, yc - 0.032],
            [0.5, yc - 0.017],
            [0.5, yc + 0.017],
            [0.0, yc + 0.032],
        ],
        -0.001,
        t,
        TILE,
    );
    m.extrude(
        &[[0.49, yc], [0.56, yc - 0.04], [0.64, yc], [0.56, yc + 0.04]],
        -0.001,
        t,
        TILE,
    );
    let mut knuckle = MeshBuilder::new();
    knuckle.revolve(
        Vec3::ZERO,
        &[[0.0, -0.05], [0.02, -0.05], [0.02, 0.05], [0.0, 0.05]],
        12,
        TILE,
    );
    m.append_at(&knuckle, v(0.004, yc, 0.02));
    for x in [0.1, 0.22, 0.34, 0.45, 0.56] {
        rivet(m, v(x, yc, t), Vec3::Z, 0.009);
    }
    p.hang(v(0.25, yc, 0.0), -Vec3::Z);
}

/// A convex plate in the x-y plane with chamfered corners, on the leaf face.
fn plate(m: &mut MeshBuilder, c: [f32; 2], half: [f32; 2], z1: f32) {
    let ch = half[0].min(half[1]) * 0.5;
    let (x, y) = (half[0], half[1]);
    let pts = [
        [-x + ch, -y],
        [x - ch, -y],
        [x, -y + ch],
        [x, y - ch],
        [x - ch, y],
        [-x + ch, y],
        [-x, y - ch],
        [-x, -y + ch],
    ]
    .map(|q| [q[0] + c[0], q[1] + c[1]]);
    m.extrude(&pts, -0.001, z1, TILE);
}

/// A keyhole plate with a hole through it (an octagon, 8 mm by 20 mm).
fn keyhole_plate(p: &mut Parts, at: [f32; 2]) {
    let hole: Vec<[f32; 2]> = (0..8)
        .map(|k| {
            let a = std::f32::consts::TAU * k as f32 / 8.0;
            [at[0] + 0.005 * a.cos(), at[1] + 0.012 * a.sin()]
        })
        .collect();
    let (x, y) = (0.026f32, 0.058f32);
    let ch = 0.014;
    let outline = [
        [-x + ch, -y],
        [x - ch, -y],
        [x, -y + ch],
        [x, y - ch],
        [x - ch, y],
        [-x + ch, y],
        [-x, y - ch],
        [-x, -y + ch],
    ]
    .map(|q| [q[0] + at[0], q[1] + at[1]]);
    p.on(Surface::Iron)
        .extrude_with_holes(&outline, &[hole], 0.005, TILE);
    p.hang(v(at[0], at[1] - y * 0.8, 0.0), -Vec3::Z);
}

fn ring_handle(p: &mut Parts) {
    let (x, y) = (0.86, 1.05);
    let m = p.on(Surface::Iron);
    let mut boss = MeshBuilder::new();
    boss.revolve(
        Vec3::ZERO,
        &[[0.0, 0.0], [0.05, 0.0], [0.045, 0.012], [0.0, 0.02]],
        16,
        TILE,
    );
    m.append(
        &boss,
        Quat::from_rotation_arc(Vec3::Y, Vec3::Z),
        v(x, y, 0.0),
    );
    m.cuboid(
        v(x - 0.007, y - 0.03, 0.012),
        v(x + 0.007, y + 0.0, 0.04),
        TILE,
    );
    wire_ring(
        m,
        v(x, y - 0.052, 0.033),
        (Vec3::X, Vec3::Y),
        (0.055, 0.055),
        0.008,
        (24, 8),
    );
    p.hang(v(x, y, 0.0), -Vec3::Z);
    keyhole_plate(p, [x, y - 0.2]);
}

fn latch_handle(p: &mut Parts) {
    let (x, y) = (0.88, 1.05);
    let m = p.on(Surface::Iron);
    plate(m, [x, y], [0.03, 0.1], 0.006);
    // The bar a hand takes, on two standoffs, and the thumb piece above it.
    m.beam(
        v(x, y - 0.06, 0.036),
        v(x, y + 0.06, 0.036),
        0.016,
        0.012,
        Vec3::X,
        TILE,
    );
    for dy in [-0.05f32, 0.05] {
        m.cuboid(
            v(x - 0.007, y + dy - 0.007, 0.0),
            v(x + 0.007, y + dy + 0.007, 0.036),
            TILE,
        );
    }
    m.cuboid(
        v(x - 0.014, y + 0.06, 0.03),
        v(x + 0.014, y + 0.095, 0.045),
        TILE,
    );
    p.hang(v(x, y, 0.0), -Vec3::Z);
    keyhole_plate(p, [x, y - 0.2]);
}

fn knocker(p: &mut Parts) {
    let (x, y) = (0.5, 1.62);
    let m = p.on(Surface::Iron);
    plate(m, [x, y - 0.02], [0.05, 0.1], 0.006);
    m.cuboid(
        v(x - 0.01, y - 0.0, 0.006),
        v(x + 0.01, y + 0.04, 0.045),
        TILE,
    );
    wire_ring(
        m,
        v(x, y - 0.065, 0.04),
        (Vec3::X, Vec3::Y),
        (0.06, 0.07),
        0.01,
        (24, 8),
    );
    let mut strike = MeshBuilder::new();
    strike.revolve(
        Vec3::ZERO,
        &[[0.0, 0.0], [0.03, 0.0], [0.026, 0.014], [0.0, 0.02]],
        12,
        TILE,
    );
    m.append(
        &strike,
        Quat::from_rotation_arc(Vec3::Y, Vec3::Z),
        v(x, y - 0.17, 0.0),
    );
    p.hang(v(x, y - 0.02, 0.0), -Vec3::Z);
}

/// The hardware of a door leaf 1.0 x 2.1 m: its outer face is z = 0, the hinge edge x = 0, the
/// floor y = 0.
pub fn door_hardware(kind: HardwareKind) -> Parts {
    let mut p = Parts::new();
    strap(&mut p, 0.40);
    strap(&mut p, 1.75);
    match kind {
        HardwareKind::Ring => ring_handle(&mut p),
        HardwareKind::Latch => latch_handle(&mut p),
        HardwareKind::Knocker => knocker(&mut p),
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_bracket_has_two_riveted_plates_and_scrolls_of_24_segments_or_more() {
        let p = bracket(BracketKind::Sign, 4);
        assert_eq!(p.1.hangs.iter().filter(|c| c.dir.z < -0.9).count(), 2);
        let (lo, hi) = p.bounds();
        assert!(hi.z > 0.9 && hi.z < 1.2, "arm reaches {:.2}", hi.z);
        assert!(lo.y < -0.55 && lo.y > -0.7);
        // A scroll is built from at least 24 straight segments per turn: the sweep adds 8 triangles
        // and 4 quads per segment, so the whole bracket has well over 24 * 8 triangles.
        assert!(
            p.triangles() > 24 * 8 * 2 && p.triangles() < 3500,
            "{}",
            p.triangles()
        );
        assert!(
            p.1.ends.len() >= 2,
            "both scroll ends are finished with a finial"
        );
    }

    #[test]
    fn door_hardware_stays_on_the_leaf_and_reaches_for_a_hand() {
        for kind in [
            HardwareKind::Ring,
            HardwareKind::Latch,
            HardwareKind::Knocker,
        ] {
            let p = door_hardware(kind);
            let (lo, hi) = p.bounds();
            assert!(lo.x > -0.03 && hi.x < 1.0, "{kind:?} {lo:?} {hi:?}");
            assert!(lo.y > 0.3 && hi.y < 2.0);
            assert!(hi.z > 0.03 && hi.z < 0.08, "{kind:?} stands {} proud", hi.z);
            assert!(p.1.hangs.len() >= 3);
            // Strap hinges are 0.5 to 0.8 m long.
            assert!(hi.x - lo.x >= 0.5);
        }
    }

    #[test]
    fn the_clip_and_hanger_brackets_build_something() {
        assert!(bracket(BracketKind::PipeClip, 0).triangles() > 50);
        assert!(bracket(BracketKind::GutterHanger, 0).triangles() > 20);
        assert!(bracket(BracketKind::Lantern, 0).triangles() > 200);
    }
}
