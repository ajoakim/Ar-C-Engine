//! Helpers of the hero builders: placing a wall-local part on a house, rigid boxes for the warp,
//! roof slabs, dormers, the stepped gable and finials.

use engine_sdk::{Quat, Vec3};

use crate::kit::facade::common::{block, tile_of, v, wood};
use crate::kit::town::Rigid;
use crate::kit::{MeshBuilder, Parts, Surface};

/// Where a wall-local frame (x along the wall, z out of it) stands in the house.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub yaw: f32,
    pub at: Vec3,
}

impl Frame {
    pub(crate) fn rot(self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    /// Place `local` on `out`.
    pub(crate) fn put(self, out: &mut Parts, local: &Parts) {
        out.place(local, self.rot(), self.at);
    }

    /// A box in wall-local coordinates as a rigid part of the house (for [`crate::kit::town::warp`]).
    pub(crate) fn rigid(self, lo: Vec3, hi: Vec3) -> Rigid {
        let (a, b) = (self.rot() * lo, self.rot() * hi);
        let centre = self.rot() * ((lo + hi) * 0.5) + self.at;
        Rigid {
            at: centre,
            lo: a.min(b) + self.at,
            hi: a.max(b) + self.at,
        }
    }
}

/// A closed roof slab under the polygon `top` (4 points, counter-clockwise seen from above):
/// the top face, the underside `thick` lower and the four edges.
pub(crate) fn slab4(m: &mut MeshBuilder, top: [Vec3; 4], thick: f32, tile: f32) {
    let n = (top[1] - top[0]).cross(top[3] - top[0]).normalize_or_zero();
    let down = -n * thick;
    m.quad(top, tile);
    m.quad(
        [top[3] + down, top[2] + down, top[1] + down, top[0] + down],
        tile,
    );
    for i in 0..4 {
        let (a, b) = (top[i], top[(i + 1) % 4]);
        m.quad([a + down, b + down, b, a], tile);
    }
}

/// A square pyramid finial of base `s` and height `h` standing at `at`.
pub(crate) fn finial(p: &mut Parts, at: Vec3, s: f32, h: f32, key: u32) {
    block(p, Surface::Stone, at, at + v(s, s * 1.2, s), key);
    let c = at + v(s * 0.5, s * 1.2, s * 0.5);
    let ring = |r: f32, y: f32| -> Vec<Vec3> {
        vec![
            v(c.x - r, y, c.z + r),
            v(c.x + r, y, c.z + r),
            v(c.x + r, y, c.z - r),
            v(c.x - r, y, c.z - r),
        ]
    };
    // Rings counter-clockwise seen from the next ring (above): +x then -z is clockwise from above,
    // so the order above is front-left, front-right, back-right, back-left.
    let lo = ring(s * 0.42, c.y);
    let hi = ring(0.004, c.y + h);
    p.on(Surface::Stone)
        .loft(&[lo, hi], true, tile_of(Surface::Stone));
}

/// A dormer on the front slope of a roof whose ridge runs along x: its front wall stands in the plane
/// `z_front`, `w` wide, on a slope that rises `pitch` per metre towards the back from the height
/// `y_slope` at `z_front`. Local x is along the ridge, centred at 0.
#[allow(clippy::too_many_arguments)]
pub(crate) fn dormer(
    p: &mut Parts,
    w: f32,
    z_front: f32,
    y_slope: f32,
    pitch: f32,
    plaster: Surface,
    timber: Surface,
    roofing: Surface,
    key: u32,
) {
    use crate::kit::facade::{Rect, WindowSpec, WindowStyle, default_panes, window_styled};
    let hw = w * 0.5;
    let (yb, yh) = (y_slope - 0.15, y_slope + 1.05);
    let yr = yh + 0.28;
    // Cheeks: triangles from the front wall back to where the eave line meets the slope.
    let z_e = z_front - (yh - y_slope) / pitch;
    let mut cheek = |x: f32, up: bool| {
        // The plate in front is 0.2 m deep and has its own end faces on these planes.
        let (a, b, c) = (
            v(x, yb, z_front - 0.2),
            v(x, yh, z_front - 0.2),
            v(x, yh, z_e),
        );
        let m = p.on(plaster);
        let inner = |q: Vec3| q + Vec3::X * if up { 0.01 } else { -0.01 };
        if up {
            m.tri([a, b, c], 1.6);
            m.tri([inner(a), inner(c), inner(b)], 1.6);
        } else {
            m.tri([a, c, b], 1.6);
            m.tri([inner(a), inner(b), inner(c)], 1.6);
        }
    };
    cheek(-hw, true);
    cheek(hw, false);
    // Front wall: a plate with the window hole, timber frame round it, plaster gable above.
    let rect = Rect { w: 0.6, h: 0.9 };
    let sill = 0.12;
    let hole = vec![
        [hw - 0.3, sill],
        [hw + 0.3, sill],
        [hw + 0.3, sill + rect.h],
        [hw - 0.3, sill + rect.h],
    ];
    let mut wm = MeshBuilder::new();
    wm.extrude_with_holes(
        &[[0.0, 0.0], [w, 0.0], [w, yh - yb], [0.0, yh - yb]],
        &[hole],
        0.2,
        5.0,
    );
    p.on(plaster).append_at(&wm, v(-hw, yb, z_front - 0.2));
    p.on(plaster).tri(
        [v(-hw, yh, z_front), v(hw, yh, z_front), v(0.0, yr, z_front)],
        1.6,
    );
    let spec = WindowSpec {
        rect,
        reveal: 0.12,
        panes: default_panes(rect),
        quarries: false,
        seed: key,
    };
    let style = WindowStyle {
        room: false,
        ..WindowStyle::from_seed(key)
    };
    let win = window_styled(&spec, &style);
    p.place_at(&win, v(0.0, yb + sill, z_front));
    // Corner posts and a head rail in timber.
    for s in [-1.0f32, 1.0] {
        wood(
            p,
            timber,
            v(s * (hw - 0.054), yb + 0.004, z_front + 0.02),
            v(s * (hw - 0.054), yh, z_front + 0.02),
            0.1,
            0.07,
            Vec3::Z,
            key,
        );
    }
    wood(
        p,
        timber,
        v(-hw + 0.104, yh - 0.05, z_front + 0.02),
        v(hw - 0.104, yh - 0.05, z_front + 0.02),
        0.07,
        0.1,
        Vec3::Y,
        key + 1,
    );
    // Roof: two slabs from the ridge to the eaves, running back to the main slope.
    let z_b = z_front - (yr - y_slope) / pitch;
    let (zf, ox) = (z_front + 0.18, hw + 0.1);
    let t = tile_of(Surface::Tile);
    let m = p.on(roofing);
    slab4(
        m,
        [
            v(-ox, yh - 0.02, zf),
            v(-ox, yh - 0.02, z_e),
            v(0.0, yr, z_b),
            v(0.0, yr, zf),
        ],
        0.06,
        t,
    );
    slab4(
        m,
        [
            v(ox, yh - 0.02, z_e),
            v(ox, yh - 0.02, zf),
            v(0.0, yr, zf),
            v(0.0, yr, z_b),
        ],
        0.06,
        t,
    );
}

/// Remove the triangles of `m` that lie in the plane `x = plane` (within 6 cm): the gable face the
/// roof builder made, replaced by a gable wall with openings.
pub(crate) fn strip_plane_x(m: &mut MeshBuilder, plane: f32) {
    let keep: Vec<u32> = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| {
            !t.iter().all(|&i| {
                let x = m.vertices[i as usize].position[0] - plane;
                (-0.13..0.02).contains(&x)
            })
        })
        .flatten()
        .copied()
        .collect();
    m.indices = keep;
}

/// The front gable wall of a house whose ridge runs front to back: a plaster plate from the wall
/// top up to the apex with `hole` cut for a window, timbered when `timber` is given. Returns the
/// window's origin (middle of its bottom edge) in the house frame. `half` is half the span, `zf`
/// the front plane, `y` the wall top.
pub(crate) fn gable_wall(
    p: &mut Parts,
    plaster: Surface,
    timber: Option<Surface>,
    (half, y, zf, pitch): (f32, f32, f32, f32),
    win: (f32, f32),
    key: u32,
) -> Vec3 {
    let apex = half * pitch;
    let (ww, wh) = win;
    let sill = (apex * 0.3).max(0.3);
    let hole = vec![
        [-ww * 0.5, sill],
        [ww * 0.5, sill],
        [ww * 0.5, sill + wh],
        [-ww * 0.5, sill + wh],
    ];
    let mut m = MeshBuilder::new();
    m.extrude_with_holes(&[[-half, 0.0], [half, 0.0], [0.0, apex]], &[hole], 0.3, 5.0);
    p.on(plaster).append_at(&m, v(0.0, y + 0.16, zf - 0.3));
    if let Some(t) = timber {
        let y0 = y + 0.16;
        let zt = zf + 0.005;
        wood(
            p,
            t,
            v(-half, y0 + 0.08, zt + 0.004 * 0.0),
            v(half, y0 + 0.08, zt + 0.004 * 0.0),
            0.07,
            0.16,
            Vec3::Y,
            key,
        );
        let collar = sill + wh + 0.25;
        wood(
            p,
            t,
            v(-half * (1.0 - collar / apex), y0 + collar, zt + 0.004 * 1.0),
            v(half * (1.0 - collar / apex), y0 + collar, zt + 0.004 * 1.0),
            0.07,
            0.12,
            Vec3::Y,
            key + 1,
        );
        for s in [-1.0f32, 1.0] {
            // Window posts and struts to the rake.
            wood(
                p,
                t,
                v(s * (ww * 0.5 + 0.1), y0, zt + 0.004 * 2.0),
                v(s * (ww * 0.5 + 0.1), y0 + collar, zt + 0.004 * 2.0),
                0.1,
                0.07,
                Vec3::Z,
                key + 2,
            );
            wood(
                p,
                t,
                v(s * (ww * 0.5 + 0.1), y0 + collar, zt + 0.004 * 3.0),
                v(s * half * 0.35, y0 + apex * 0.65, zt + 0.004 * 3.0),
                0.1,
                0.07,
                Vec3::Z,
                key + 3,
            );
        }
        wood(
            p,
            t,
            v(0.0, y0 + collar, zt + 0.004 * 4.0),
            v(0.0, y0 + apex - 0.05, zt + 0.004 * 4.0),
            0.14,
            0.07,
            Vec3::Z,
            key + 4,
        );
    }
    v(0.0, y + 0.16 + sill, zf)
}

/// The stepped front gable of a merchant house (Renaissance): a stone-coped parapet slab 0.30
/// thick in front of the gable triangle with a window hole, and finials. `half` is half the gable
/// width, `y` the wall top, `zf` the front plane; steps rise with `pitch`. Returns the window's
/// origin.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stepped_gable(
    p: &mut Parts,
    plaster: Surface,
    half: f32,
    y: f32,
    zf: f32,
    pitch: f32,
    win: (f32, f32),
    key: u32,
) -> Vec3 {
    let steps = 4;
    let seg = half / (steps as f32 + 0.6);
    // Outline, counter-clockwise: up the right side in steps, down the left.
    let level = |x_in: f32| y + pitch * (half - x_in) + 0.14;
    let mut pts: Vec<[f32; 2]> = vec![[-half, 0.0], [half, 0.0]];
    let mut right = Vec::new();
    for j in 0..steps {
        let (xo, xi) = (half - seg * j as f32, half - seg * (j + 1) as f32);
        right.push((xo, xi, level(xi)));
    }
    for &(xo, xi, yl) in &right {
        pts.push([xo, yl - y]);
        pts.push([xi, yl - y]);
    }
    let top = right.last().map_or(y, |r| r.2);
    pts.push([0.0, top - y]);
    for &(xo, xi, yl) in right.iter().rev() {
        pts.push([-xi, yl - y]);
        pts.push([-xo, yl - y]);
    }
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4);
    let (ww, wh) = win;
    let sill = 1.3;
    let hole = vec![
        [-ww * 0.5, sill],
        [ww * 0.5, sill],
        [ww * 0.5, sill + wh],
        [-ww * 0.5, sill + wh],
    ];
    let mut m = MeshBuilder::new();
    m.extrude_with_holes(&pts, &[hole], 0.3, 5.0);
    p.on(plaster).append_at(&m, v(0.0, y, zf + 0.05 - 0.3));
    // Coping stones on the flats and finials at the corners.
    for (i, &(xo, xi, yl)) in right.iter().enumerate() {
        for s in [-1.0f32, 1.0] {
            let (a, b) = (s * xi, s * xo);
            block(
                p,
                Surface::Stone,
                v(a.min(b) - 0.03, yl, zf - 0.22),
                v(a.max(b) + 0.03, yl + 0.09, zf + 0.09),
                key + i as u32 * 2 + u32::from(s > 0.0),
            );
        }
        finial(
            p,
            v(xo - 0.07, yl + 0.09, zf - 0.1),
            0.14,
            0.22,
            key + 40 + i as u32,
        );
        finial(
            p,
            v(-xo - 0.07, yl + 0.09, zf - 0.1),
            0.14,
            0.22,
            key + 60 + i as u32,
        );
    }
    finial(p, v(-0.09, top + 0.09, zf - 0.1), 0.18, 0.34, key + 99);
    v(0.0, y + sill, zf + 0.05)
}

/// Drop the faces that look straight down from the ground plane: nobody sees the underside of a
/// foundation, and they only fight each other (the audit's COPLANAR rule).
pub(crate) fn strip_ground_faces(p: &mut Parts) {
    for m in p.0.values_mut() {
        let keep: Vec<u32> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|t| {
                !t.iter().all(|&i| {
                    let vx = &m.vertices[i as usize];
                    vx.position[1].abs() < 0.005 && vx.normal[1] < -0.9
                })
            })
            .flatten()
            .copied()
            .collect();
        m.indices = keep;
    }
}
