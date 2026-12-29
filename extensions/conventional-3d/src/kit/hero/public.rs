//! The public buildings (01 section 4 E to H): Rathaus with its arcade, gate tower, church and mill.
//!
//! Masonry buildings are boxes of `kit::facade` walls (stone windows, doors with real surrounds)
//! with their own features on top; the mill is a house from `townhouse.rs` with a wheel, a sluice
//! and a plank quay. Frame of the result: origin in the middle of the footprint at ground level,
//! the front facing +Z. None of them is warped: stone does not sag.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_sdk::{Quat, Vec3};

use super::common::{Frame, dormer, finial};
use super::townhouse::{self, Dr, House, PipeAt};
use super::{HeroKind, Lot};
use crate::kit::facade::common::{WALL_T, arched_poly, block, rect_poly, tile_of, v, wood};
use crate::kit::facade::quoin::{Corner, run};
use crate::kit::facade::wall::wall;
use crate::kit::facade::{
    Brace, DoorSpec, DoorStyle, FrameKind, Head, Rect, STEP, WallSpec, WindowSpec, WindowStyle,
    default_panes, door_hole, door_styled, window_styled,
};
use crate::kit::metal::{self, HardwareKind, LanternKind};
use crate::kit::town::{RoofSpec, roof};
use crate::kit::{Emblem, MeshBuilder, Parts, RoofShape, Surface, hash01};

struct Win {
    cx: f32,
    sill: f32,
    rect: Rect,
}

#[derive(Default)]
struct Side {
    wins: Vec<Win>,
    door: Option<(f32, DoorSpec, DoorStyle)>,
}

fn dr(w: f32, h: f32, head: Head, stone: bool, seed: u32) -> (DoorSpec, DoorStyle) {
    (
        DoorSpec {
            rect: Rect { w, h },
            boards: 5,
            open: false,
            seed,
        },
        DoorStyle {
            head,
            stone,
            hardware: HardwareKind::Ring,
        },
    )
}

fn masonry_wall(len: f32, h: f32, holes: Vec<Vec<[f32; 2]>>, outer: Surface, seed: u32) -> Parts {
    wall(&WallSpec {
        len,
        h,
        holes,
        outer,
        damage: false,
        bands: Vec::new(),
        seed,
        margin: 0.5,
        foot: false,
    })
    .0
}

/// One wall with its windows and door, in the frame `fr`.
fn face(out: &mut Parts, fr: Frame, len: f32, h: f32, outer: Surface, side: &Side, seed: u32) {
    let mut holes: Vec<Vec<[f32; 2]>> = side
        .wins
        .iter()
        .map(|w| {
            rect_poly(
                w.cx - w.rect.w * 0.5,
                w.sill,
                w.cx + w.rect.w * 0.5,
                w.sill + w.rect.h,
            )
        })
        .collect();
    if let Some((cx, spec, style)) = &side.door {
        let hole = door_hole(spec.rect, style.head);
        holes.push(hole.iter().map(|p| [p[0] + cx, p[1] + STEP]).collect());
    }
    let mut p = masonry_wall(len, h, holes, outer, seed);
    for (i, w) in side.wins.iter().enumerate() {
        let spec = WindowSpec {
            rect: w.rect,
            reveal: 0.14,
            panes: default_panes(w.rect),
            quarries: i % 2 == 1,
            seed: seed + i as u32,
        };
        let mut style = WindowStyle::from_seed(seed + i as u32 * 7);
        style.frame = FrameKind::Stone;
        p.place_at(&window_styled(&spec, &style), v(w.cx, w.sill, 0.0));
    }
    if let Some((cx, spec, style)) = &side.door {
        p.place_at(&door_styled(spec, style), v(*cx, STEP, 0.0));
    }
    fr.put(out, &p);
}

/// The four walls of a box of `w` by `d`, `h` high from `y0`; sides in the order front, right,
/// back, left.
fn shell(
    out: &mut Parts,
    (w, d): (f32, f32),
    (y0, h): (f32, f32),
    outer: Surface,
    sides: &[Side; 4],
    seed: u32,
) {
    let (x0, x1, zf, zb) = (-w * 0.5, w * 0.5, d * 0.5, -d * 0.5);
    let t = WALL_T;
    let frames = [
        (0.0, v(x0, y0, zf), w),
        (FRAC_PI_2, v(x1, y0, zf - t), d - 2.0 * t),
        (PI, v(x1, y0, zb), w),
        (-FRAC_PI_2, v(x0, y0, zb + t), d - 2.0 * t),
    ];
    for (i, (yaw, at, len)) in frames.iter().enumerate() {
        let fr = Frame { yaw: *yaw, at: *at };
        face(out, fr, *len, h, outer, &sides[i], seed + i as u32 * 13);
    }
}

/// `n` windows evenly across `len` at height `sill`, none within 1.3 m of a door at `door`.
fn row(len: f32, n: u32, sill: f32, rect: Rect, door: Option<f32>) -> Vec<Win> {
    (0..n)
        .map(|i| (i as f32 + 0.5) / n as f32 * len)
        .filter(|cx| door.is_none_or(|d| (cx - d).abs() > 1.3))
        .map(|cx| Win { cx, sill, rect })
        .collect()
}

/// A ring of `n` points of radius `r` at `(cx, y, cz)`, counter-clockwise seen from above.
fn ring(cx: f32, cz: f32, r: f32, y: f32, n: u32, phase: f32) -> Vec<Vec3> {
    (0..n)
        .map(|i| {
            let a = phase + TAU * i as f32 / n as f32;
            v(cx + r * a.cos(), y, cz - r * a.sin())
        })
        .collect()
}

/// A drop-arch outline (two arcs of radius 0.85 of the width) over `x0..x1`, springing at
/// `spring`, counter-clockwise.
fn pointed_poly(x0: f32, x1: f32, y0: f32, spring: f32, n: u32) -> Vec<[f32; 2]> {
    let w = x1 - x0;
    let r = 0.85 * w;
    let a_max = ((r - w * 0.5) / r).acos();
    let mut p = vec![[x0, y0], [x1, y0], [x1, spring]];
    for i in 1..=n {
        let a = a_max * i as f32 / n as f32;
        p.push([x1 - r + r * a.cos(), spring + r * a.sin()]);
    }
    for i in (1..n).rev() {
        let a = a_max * i as f32 / n as f32;
        p.push([x0 + r - r * a.cos(), spring + r * a.sin()]);
    }
    p.push([x0, spring]);
    p
}

fn lantern(out: &mut Parts, lamps: &mut Vec<Vec3>, at: Vec3) {
    out.place_at(&metal::lantern(LanternKind::Wall), at);
    lamps.push(at + v(0.0, -0.2, 0.3));
}

/// A gable roof over a box of `w` by `d`; the ridge runs along x, or along z with `along_z`.
fn gable_roof(
    out: &mut Parts,
    (w, d): (f32, f32),
    (y, pitch, eave): (f32, f32, f32),
    surface: Surface,
    along_z: bool,
    seed: u32,
    roofed: bool,
) {
    if !roofed {
        return;
    }
    let (rw, rd) = if along_z { (d, w) } else { (w, d) };
    let mut r = Parts::new();
    roof(
        &mut r,
        &RoofSpec {
            shape: RoofShape::Gable,
            w: rw,
            d: rd,
            y,
            pitch,
            surface,
            plaster: Surface::Plaster,
            timber: Surface::Timber,
            chimney: None,
            dormers: 0,
            zwerch: None,
            seed,
            gable_window: false,
            eave,
        },
    );
    let q = if along_z {
        Quat::from_rotation_y(FRAC_PI_2)
    } else {
        Quat::IDENTITY
    };
    out.place(&r, q, Vec3::ZERO);
}

/// A plain stone string course round a box.
fn string_course(out: &mut Parts, (w, d): (f32, f32), y: f32, key: u32) {
    let (hw, hd) = (w * 0.5, d * 0.5);
    for (lo, hi) in [
        (
            v(-hw - 0.05, y, hd - 0.02),
            v(hw + 0.05, y + 0.14, hd + 0.05),
        ),
        (
            v(-hw - 0.05, y, -hd - 0.05),
            v(hw + 0.05, y + 0.14, -hd + 0.02),
        ),
        (
            v(hw - 0.02, y, -hd + 0.02),
            v(hw + 0.05, y + 0.14, hd - 0.02),
        ),
        (
            v(-hw - 0.05, y, -hd + 0.02),
            v(-hw + 0.02, y + 0.14, hd - 0.02),
        ),
    ] {
        block(out, Surface::Stone, lo, hi, key);
    }
}

fn rathaus(lot: &Lot, seed: u32, roofed: bool) -> (Parts, Vec<Vec3>) {
    let (w, d) = (lot.width.clamp(14.0, 18.0), lot.depth.clamp(10.0, 12.0));
    let (h0, storey) = (4.2f32, 3.1f32);
    let top = h0 + storey * 2.0;
    let mut out = Parts::new();
    let mut lamps = Vec::new();
    let (hw, hd) = (w * 0.5, d * 0.5);
    let wr = Rect { w: 0.9, h: 1.5 };
    let none = Side::default;
    // Arcade: four arches in the front wall between 0.9 m piers, with the piers running back.
    let pier = 0.9;
    let aw = (w - 5.0 * pier) / 4.0;
    let holes: Vec<_> = (0..4)
        .map(|i| {
            let x0 = pier + i as f32 * (aw + pier);
            arched_poly(x0, x0 + aw, 0.0, 2.5, aw * 0.5, 14)
        })
        .collect();
    out.place_at(
        &masonry_wall(w, h0, holes, Surface::Ashlar, seed),
        v(-hw, 0.0, hd),
    );
    for i in 0..5 {
        let x0 = -hw + i as f32 * (aw + pier);
        let (xa, xb) = (
            x0 + if i == 0 { 0.01 } else { 0.0 },
            x0 + pier - if i == 4 { 0.01 } else { 0.0 },
        );
        let (lo, hi) = (v(xa, 0.0, hd - 1.4), v(xb, h0, hd - WALL_T));
        block(&mut out, Surface::Ashlar, lo, hi, seed + i);
    }
    // Loggia: floor, barrel vault, ceiling slab, back wall with door and windows, side walls.
    let depth = 3.4;
    block(
        &mut out,
        Surface::Stone,
        v(-hw + 0.01, 0.0, hd - depth),
        v(hw - 0.01, 0.1, hd - 0.01),
        seed + 9,
    );
    // The vault springs at the arches' crowns, so a low viewer never sees into its masonry.
    let (n, spring) = (10u32, 2.5 + aw * 0.5 - 0.02);
    for k in 0..n {
        let z = |k: u32| hd - WALL_T - (depth - WALL_T) * k as f32 / n as f32;
        let y = |k: u32| spring + 0.14 * (PI * k as f32 / n as f32).sin();
        let (z0, z1, y0, y1) = (z(k + 1), z(k), y(k + 1), y(k));
        out.on(Surface::Plaster).quad(
            [
                v(-hw + 0.01, y0, z0),
                v(hw - 0.01, y0, z0),
                v(hw - 0.01, y1, z1),
                v(-hw + 0.01, y1, z1),
            ],
            3.0,
        );
    }
    // The shell's front end, seen through the arches above the vault's springing.
    let zc = hd - WALL_T - 0.01;
    out.on(Surface::Plaster).quad(
        [
            v(-hw + 0.01, spring, zc),
            v(hw - 0.01, spring, zc),
            v(hw - 0.01, spring + 0.25, zc),
            v(-hw + 0.01, spring + 0.25, zc),
        ],
        3.0,
    );
    block(
        &mut out,
        Surface::Plank,
        v(-hw + 0.01, h0 - 0.1, hd - depth + 0.01),
        v(hw - 0.01, h0 + 0.05, hd - 0.1),
        seed + 3,
    );
    let (ds, dst) = dr(1.2, 2.3, Head::Round, true, seed + 5);
    let back = Side {
        wins: vec![
            Win {
                cx: w * 0.2,
                sill: 1.2,
                rect: wr,
            },
            Win {
                cx: w * 0.8,
                sill: 1.2,
                rect: wr,
            },
        ],
        door: Some((w * 0.5, ds, dst)),
    };
    let rear = d - depth;
    let sides = [
        back,
        Side {
            wins: row(rear - 2.0 * WALL_T, 2, 1.4, wr, None),
            door: None,
        },
        none(),
        Side {
            wins: row(rear - 2.0 * WALL_T, 2, 1.4, wr, None),
            door: None,
        },
    ];
    let mut base = Parts::new();
    shell(
        &mut base,
        (w, rear),
        (0.0, h0),
        Surface::Ashlar,
        &sides,
        seed + 20,
    );
    out.place_at(&base, v(0.0, 0.0, -depth * 0.5));
    for (yaw, at) in [
        (FRAC_PI_2, v(hw, 0.0, hd - WALL_T)),
        (-FRAC_PI_2, v(-hw, 0.0, hd - depth)),
    ] {
        let p = masonry_wall(depth - WALL_T, h0, Vec::new(), Surface::Ashlar, seed + 30);
        Frame { yaw, at }.put(&mut out, &p);
    }
    // Stair on the right, from the ground to the landing at the upper door.
    let steps = 21u32;
    let rise = h0 / steps as f32;
    let z_start = hd - 1.0;
    let z_land = z_start - 0.3 * steps as f32;
    let stair_cx = (hd - WALL_T) - (z_land - 0.7);
    // Upper storeys: two rows of windows, the stair door on the right.
    let rows = |len: f32, n: u32, door: Option<f32>| -> Vec<Win> {
        let mut r = row(len, n, 0.9, wr, door);
        r.extend(row(len, n, 0.9 + storey, wr, None));
        r
    };
    let (sd, sdst) = dr(1.1, 2.2, Head::Segment(0.25), true, seed + 8);
    let upper = [
        Side {
            wins: rows(w, 5, None),
            door: None,
        },
        Side {
            wins: rows(d - 2.0 * WALL_T, 3, Some(stair_cx)),
            door: Some((stair_cx, sd, sdst)),
        },
        Side {
            wins: rows(w, 5, None),
            door: None,
        },
        Side {
            wins: rows(d - 2.0 * WALL_T, 3, None),
            door: None,
        },
    ];
    shell(
        &mut out,
        (w, d),
        (h0, storey * 2.0),
        Surface::PlasterCream,
        &upper,
        seed + 40,
    );
    string_course(&mut out, (w, d), h0 - 0.02, seed + 5);
    for (c, x) in [(Corner::Left, -hw), (Corner::Right, hw)] {
        run(
            &mut out,
            c,
            x,
            hd,
            h0 + 0.16,
            top - 0.1,
            seed + 60 + x as u32,
        );
    }
    // Roof, three dormers, the bell turret.
    let pitch = 1.0;
    gable_roof(
        &mut out,
        (w, d),
        (top, pitch, 0.5),
        Surface::Tile,
        false,
        seed,
        roofed,
    );
    let slope = |z: f32| top + 0.16 + (hd - z) * pitch;
    for i in 0..3 {
        let x = (i as f32 - 1.0) * w * 0.28;
        let zf = hd - 0.8;
        let mut dm = Parts::new();
        dormer(
            &mut dm,
            1.1,
            zf,
            slope(zf),
            pitch,
            Surface::PlasterCream,
            Surface::Timber,
            Surface::Tile,
            seed + i,
        );
        out.place_at(&dm, v(x, 0.0, 0.0));
    }
    bell_turret(&mut out, v(0.0, top + 0.16 + hd * pitch - 0.4, 0.0), seed);
    for k in 0..steps {
        let (z0, z1) = (z_start - 0.3 * (k + 1) as f32, z_start - 0.3 * k as f32);
        let hi = v(hw + 1.3, rise * (k + 1) as f32, z1);
        // One stretch of stone under the flight, not a strip per step.
        let t = tile_of(Surface::Stone);
        out.on(Surface::Stone)
            .cuboid_anchored(v(hw, 0.0, z0), hi, t);
    }
    out.on(Surface::Stone).cuboid_anchored(
        v(hw, 0.0, z_land - 1.4),
        v(hw + 1.3, h0, z_land),
        tile_of(Surface::Stone),
    );
    // Balustrade: posts and rails along the outer edge of the flight and the landing.
    let ox = hw + 1.18;
    for k in (0..=steps).step_by(3) {
        let (z, y) = (z_start - 0.3 * k as f32, rise * k as f32);
        let (lo, hi) = (v(ox, y, z - 0.06), v(ox + 0.1, y + 0.95, z + 0.04));
        block(&mut out, Surface::Stone, lo, hi, seed + 200 + k);
    }
    let rail = |out: &mut Parts, a: Vec3, b: Vec3, d: f32, k: u32| {
        wood(out, Surface::Stone, a, b, 0.1, d, Vec3::X, k);
    };
    rail(
        &mut out,
        v(ox + 0.05, 0.95, z_start),
        v(ox + 0.05, h0 + 0.95, z_land),
        0.08,
        seed + 7,
    );
    for z in [z_land - 0.7, z_land - 1.3] {
        let (lo, hi) = (v(ox, h0, z - 0.05), v(ox + 0.1, h0 + 0.95, z + 0.05));
        block(&mut out, Surface::Stone, lo, hi, seed + 300);
    }
    rail(
        &mut out,
        v(ox + 0.05, h0 + 0.95, z_land),
        v(ox + 0.05, h0 + 0.95, z_land - 1.4),
        0.07,
        seed + 8,
    );
    lantern(
        &mut out,
        &mut lamps,
        v(-hw + pier + aw * 0.5 + 1.9, 2.8, hd - 0.05),
    );
    (out, lamps)
}

/// An octagonal bell turret on a ridge: clock faces, a drum and a 32-sided slate cone.
fn bell_turret(out: &mut Parts, base: Vec3, seed: u32) {
    let (r, hbody) = (1.15, 2.4);
    let rings = [
        ring(base.x, base.z, r, base.y, 8, PI / 8.0),
        ring(base.x, base.z, r, base.y + hbody, 8, PI / 8.0),
    ];
    out.on(Surface::PlasterCream).loft(&rings, true, 1.6);
    let yd = base.y + hbody;
    for q in 0..4 {
        let mut face = Parts::new();
        let c = v(0.0, 1.35, r * (PI / 8.0).cos() + 0.012);
        let m = face.on(Surface::Ceramic);
        for i in 0..24 {
            let (a, b) = (TAU * i as f32 / 24.0, TAU * (i + 1) as f32 / 24.0);
            let rim = |t: f32| c + v(0.62 * t.cos(), 0.62 * t.sin(), 0.0);
            m.tri([c, rim(a), rim(b)], 1.0);
        }
        let hands = face.on(Surface::Iron);
        hands.cuboid(c + v(-0.02, 0.0, 0.01), c + v(0.02, 0.5, 0.03), 0.5);
        hands.cuboid(c + v(-0.02, -0.02, 0.03), c + v(0.34, 0.02, 0.05), 0.5);
        out.place(&face, Quat::from_rotation_y(q as f32 * FRAC_PI_2), base);
    }
    let drum = [
        ring(base.x, base.z, 1.5, yd, 32, 0.0),
        ring(base.x, base.z, 1.5, yd + 0.18, 32, 0.0),
    ];
    out.on(Surface::Slate).loft(&drum, true, 2.0);
    let cone = [
        ring(base.x, base.z, 1.45, yd + 0.18, 32, 0.0),
        ring(base.x, base.z, 0.03, yd + 3.4, 32, 0.0),
    ];
    out.on(Surface::Slate).loft(&cone, true, 2.0);
    let (lo, hi) = (
        v(base.x - 0.05, yd + 3.4, base.z - 0.05),
        v(base.x + 0.05, yd + 3.9, base.z + 0.05),
    );
    block(out, Surface::Brass, lo, hi, seed);
}

fn gate_tower(lot: &Lot, seed: u32, roofed: bool) -> (Parts, Vec<Vec3>) {
    let (w, d) = (lot.width.clamp(6.5, 8.0), lot.depth.clamp(5.5, 7.0));
    let h = 13.0;
    let mut out = Parts::new();
    let mut lamps = Vec::new();
    let (hw, hd) = (w * 0.5, d * 0.5);
    let (px0, px1, spring) = (-1.7f32, 1.7f32, 1.3f32);
    let arch = pointed_poly(px0, px1, 0.0, spring, 10);
    let slit = |cx: f32, y: f32| rect_poly(cx - 0.08, y, cx + 0.08, y + 0.95);
    let pass: Vec<[f32; 2]> = arch.iter().map(|p| [p[0] + hw, p[1]]).collect();
    // Front and back: the passage mouth and arrow slits.
    for (yaw, at) in [(0.0, v(-hw, 0.0, hd)), (PI, v(hw, 0.0, -hd))] {
        let holes = vec![
            pass.clone(),
            slit(1.0, 6.0),
            slit(w - 1.0, 6.0),
            slit(w * 0.5 - 0.9, 8.5),
            slit(w * 0.5 + 0.9, 8.5),
        ];
        let mut p = masonry_wall(w, h, holes, Surface::CastleStone, seed);
        p.place_at(&portcullis(), v(hw, 0.0, -0.2));
        Frame { yaw, at }.put(&mut out, &p);
    }
    for (yaw, at) in [
        (FRAC_PI_2, v(hw, 0.0, hd - WALL_T)),
        (-FRAC_PI_2, v(-hw, 0.0, -hd + WALL_T)),
    ] {
        let holes = vec![slit(d * 0.5 - 1.0, 6.0), slit(d * 0.5 + 0.8, 9.0)];
        let p = masonry_wall(d - 2.0 * WALL_T, h, holes, Surface::CastleStone, seed);
        Frame { yaw, at }.put(&mut out, &p);
    }
    // The passage: a tunnel with faces inwards, paved; solid mass round it.
    let zs = [hd - WALL_T, -hd + WALL_T];
    let rings: Vec<Vec<Vec3>> = zs
        .iter()
        .rev()
        .map(|&z| arch.iter().rev().map(|p| v(p[0], p[1], z)).collect())
        .collect();
    out.on(Surface::CastleStone).loft(&rings, false, 3.0);
    block(
        &mut out,
        Surface::Paving,
        v(px0, 0.0, zs[1]),
        v(px1, 0.06, zs[0]),
        seed + 1,
    );
    let (z0, z1) = (-hd + WALL_T, hd - WALL_T);
    let cs = Surface::CastleStone;
    block(
        &mut out,
        cs,
        v(-hw + WALL_T, 0.0, z0),
        v(px0 - 0.002, h - 0.2, z1),
        seed + 2,
    );
    block(
        &mut out,
        cs,
        v(px1 + 0.002, 0.0, z0),
        v(hw - WALL_T, h - 0.2, z1),
        seed + 3,
    );
    block(
        &mut out,
        cs,
        v(px0, spring + 2.7, z0),
        v(px1, h - 0.2, z1),
        seed + 4,
    );
    block(
        &mut out,
        cs,
        v(-hw + 0.01, h - 0.2, -hd + 0.01),
        v(hw - 0.01, h - 0.02, hd - 0.01),
        seed + 5,
    );
    // Studded gate leaves standing open against the passage walls.
    for s in [-1.0f32, 1.0] {
        let x = s * (px1 - 0.3);
        let (xa, xb) = (x.min(x + s * 0.06), x.max(x + s * 0.06));
        block(
            &mut out,
            Surface::Plank,
            v(xa, 0.0, 1.0),
            v(xb, 2.4, 2.6),
            seed + 10,
        );
        let (sa, sb) = if s > 0.0 {
            (x - 0.03, x)
        } else {
            (x, x + 0.03)
        };
        for iy in 0..6 {
            for iz in 0..4 {
                let (y, z) = (0.3 + iy as f32 * 0.38, 1.15 + iz as f32 * 0.4);
                block(
                    &mut out,
                    Surface::Iron,
                    v(sa, y, z),
                    v(sb, y + 0.06, z + 0.06),
                    seed + 11,
                );
            }
        }
    }
    for (c, x) in [(Corner::Left, -hw), (Corner::Right, hw)] {
        run(&mut out, c, x, hd, 0.0, h - 2.5, seed + 30 + x as u32);
    }
    string_course(&mut out, (w, d), h - 2.6, seed);
    hoarding(&mut out, (w, d), h - 2.2, seed);
    gable_roof(
        &mut out,
        (w + 1.8, d + 1.8),
        (h - 0.2, 1.35, 0.2),
        Surface::Slate,
        false,
        seed + 3,
        roofed,
    );
    // Wings with arrow slits and merlons.
    for s in [-1.0f32, 1.0] {
        let (x0, x1) = if s < 0.0 {
            (-hw - 5.0, -hw)
        } else {
            (hw, hw + 5.0)
        };
        let wh = 7.2;
        let holes = vec![slit(1.4, 3.2), slit(3.6, 3.2)];
        let p = masonry_wall(5.0, wh, holes, cs, seed + 50);
        Frame {
            yaw: 0.0,
            at: v(x0, 0.0, 0.8),
        }
        .put(&mut out, &p);
        Frame {
            yaw: PI,
            at: v(x1, 0.0, -0.8),
        }
        .put(&mut out, &p);
        block(&mut out, cs, v(x0, 0.0, -0.5), v(x1, wh, 0.5), seed + 60);
        block(
            &mut out,
            cs,
            v(x0, wh, -0.8),
            v(x1, wh + 0.15, 0.8),
            seed + 61,
        );
        for i in 0..6 {
            let mx = x0 + 0.1 + i as f32 * 0.8;
            for z in [0.55, -0.8] {
                let (lo, hi) = (v(mx, wh + 0.15, z), v(mx + 0.5, wh + 1.05, z + 0.25));
                block(&mut out, cs, lo, hi, seed + 70 + i);
            }
        }
    }
    lantern(&mut out, &mut lamps, v(px1 + 0.5, 3.0, hd));
    (out, lamps)
}

/// A raised portcullis: the lower ends of its bars show in the vault of the arch.
fn portcullis() -> Parts {
    let mut p = Parts::new();
    for i in 0..9 {
        let x = -1.5 + i as f32 * 0.375;
        let (a, b) = (v(x, 3.0, 0.0), v(x, 3.9, 0.0));
        wood(&mut p, Surface::Iron, a, b, 0.05, 0.05, Vec3::Z, 9 + i);
    }
    let (a, b) = (v(-1.55, 3.4, 0.0), v(1.55, 3.4, 0.0));
    wood(&mut p, Surface::Iron, a, b, 0.06, 0.062, Vec3::Z, 99);
    p
}

/// A timber hoarding round the top of a tower: stepped corbels, a floor, boarded walls with
/// arrow slits.
fn hoarding(out: &mut Parts, (w, d): (f32, f32), y: f32, seed: u32) {
    let (hw, hd) = (w * 0.5, d * 0.5);
    let (ow, od) = (hw + 0.9, hd + 0.9);
    block(
        out,
        Surface::Plank,
        v(-ow, y, -od),
        v(ow, y + 0.12, od),
        seed + 40,
    );
    let sides = [
        (0.0, v(-ow, y, hd), 2.0 * ow),
        (FRAC_PI_2, v(hw, y, hd), d),
        (PI, v(ow, y, -hd), 2.0 * ow),
        (-FRAC_PI_2, v(-hw, y, -hd), d),
    ];
    for (yaw, at, len) in sides {
        let mut p = Parts::new();
        let mut x = 0.4;
        while x <= len - 0.3 {
            for (k, dep) in [(0u32, 0.45f32), (1, 0.8), (2, 0.95)] {
                let yy = -0.15 * (k as f32 + 1.0);
                let (lo, hi) = (v(x, yy, 0.0), v(x + 0.28, yy + 0.15, dep));
                block(&mut p, Surface::CastleStone, lo, hi, seed + k + x as u32);
            }
            x += 0.9;
        }
        let n = (len / 0.2).round() as u32;
        let bw = len / n as f32;
        for i in 0..n {
            let x0 = i as f32 * bw + 0.005;
            let spans: &[(f32, f32)] = if i % 6 == 3 {
                &[(0.12, 0.9), (1.6, 2.0)]
            } else {
                &[(0.12, 2.0)]
            };
            for (ya, yb) in spans {
                let (lo, hi) = (v(x0, *ya, 0.8), v(x0 + bw - 0.01, *yb, 0.9));
                block(&mut p, Surface::Plank, lo, hi, seed + 80 + i);
            }
        }
        Frame { yaw, at }.put(out, &p);
    }
}

fn church(lot: &Lot, seed: u32, roofed: bool) -> (Parts, Vec<Vec3>) {
    let w = lot.width.clamp(8.5, 10.0);
    let d = lot.depth.clamp(20.0, 24.0);
    let tw = 5.5f32;
    let mut out = Parts::new();
    let mut lamps = Vec::new();
    let (hw, hd) = (w * 0.5, d * 0.5);
    let nave_len = d - tw;
    let nave_c = -tw * 0.5;
    let nh = 8.0;
    let lancet = Rect { w: 0.8, h: 2.8 };
    let bay = (nave_len - 2.0 * WALL_T) / 5.0;
    let wins = || -> Vec<Win> {
        (0..5)
            .map(|i| Win {
                cx: (i as f32 + 0.5) * bay,
                sill: 2.3,
                rect: lancet,
            })
            .collect()
    };
    let sides = [
        Side::default(),
        Side {
            wins: wins(),
            door: None,
        },
        Side::default(),
        Side {
            wins: wins(),
            door: None,
        },
    ];
    let mut nave = Parts::new();
    shell(
        &mut nave,
        (w, nave_len),
        (0.0, nh),
        Surface::Ashlar,
        &sides,
        seed,
    );
    out.place_at(&nave, v(0.0, 0.0, nave_c));
    // Buttresses between the lancets: two stepped blocks each.
    for i in 1..5 {
        let z = nave_c + nave_len * 0.5 - WALL_T - i as f32 * bay;
        for s in [-1.0f32, 1.0] {
            for (k, (proj, y0, y1)) in [(0.7f32, 0.0f32, 4.2f32), (0.45, 4.2, 6.3)]
                .iter()
                .enumerate()
            {
                let x = s * hw;
                let (xa, xb) = if s > 0.0 {
                    (x, x + proj)
                } else {
                    (x - proj, x)
                };
                let key = seed + 7 * i as u32 + k as u32;
                block(
                    &mut out,
                    Surface::Ashlar,
                    v(xa, *y0, z - 0.3),
                    v(xb, *y1, z + 0.3),
                    key,
                );
            }
        }
    }
    let mut r = Parts::new();
    gable_roof(
        &mut r,
        (w, nave_len),
        (nh, 1.25, 0.3),
        Surface::Slate,
        true,
        seed,
        roofed,
    );
    out.place_at(&r, v(0.0, 0.0, nave_c));
    // West tower: arched door in a deep portal, belfry windows, quoins, a slate spire.
    let th = 15.5;
    let tz = hd - tw * 0.5;
    let (spec, style) = dr(1.6, 2.5, Head::Round, false, seed + 3);
    let belfry = |sill: f32, rect: Rect| Win {
        cx: tw * 0.5,
        sill,
        rect,
    };
    let flank = || Side {
        wins: vec![
            belfry(11.0, Rect { w: 0.9, h: 1.8 }),
            belfry(5.0, Rect { w: 0.5, h: 1.4 }),
        ],
        door: None,
    };
    let sides = [
        Side {
            wins: Vec::new(),
            door: Some((tw * 0.5, spec, style)),
        },
        flank(),
        Side::default(),
        flank(),
    ];
    let mut tower = Parts::new();
    shell(
        &mut tower,
        (tw, tw),
        (0.0, th),
        Surface::Ashlar,
        &sides,
        seed + 9,
    );
    out.place_at(&tower, v(0.0, 0.0, tz));
    for (c, x) in [(Corner::Left, -tw * 0.5), (Corner::Right, tw * 0.5)] {
        run(&mut out, c, x, hd, 0.0, th, seed + 20 + x as u32);
    }
    let (pw, ph) = (3.0f32, 4.3f32);
    let door_poly: Vec<[f32; 2]> = door_hole(Rect { w: 1.6, h: 2.5 }, Head::Round)
        .iter()
        .map(|p| [p[0] + pw * 0.5, p[1] + STEP])
        .collect();
    let mut plate = MeshBuilder::new();
    plate.extrude_with_holes(
        &[[0.0, 0.0], [pw, 0.0], [pw, ph], [0.0, ph]],
        &[door_poly],
        0.34,
        1.0,
    );
    out.on(Surface::Quoin)
        .append_at(&plate, v(-pw * 0.5, 0.0, hd));
    let y = th;
    let (lo, hi) = (
        v(-tw * 0.5 - 0.1, y, tz - tw * 0.5 - 0.1),
        v(tw * 0.5 + 0.1, y + 0.3, tz + tw * 0.5 + 0.1),
    );
    block(&mut out, Surface::Stone, lo, hi, seed + 50);
    let spire = [
        ring(0.0, tz, 2.45, y + 0.3, 8, PI / 8.0),
        ring(0.0, tz, 0.04, y + 10.3, 8, PI / 8.0),
    ];
    out.on(Surface::Slate).loft(&spire, true, 2.0);
    finial(&mut out, v(-0.1, y + 10.2, tz - 0.1), 0.2, 0.5, seed);
    lantern(&mut out, &mut lamps, v(2.2, 3.0, hd + 0.34));
    (out, lamps)
}

fn mill(lot: &Lot, seed: u32, roofed: bool, warped: bool) -> (Parts, Vec<Vec3>) {
    let h = |k: u32| hash01(seed, k);
    let (w, d) = (lot.width.clamp(7.5, 9.0), lot.depth.clamp(8.0, 10.0));
    let (spec, style) = dr(1.0, 2.0, Head::Flat, false, seed);
    let house = House {
        w,
        d,
        storeys: vec![3.2, 2.7],
        front: vec![0.0, 0.0],
        right: vec![0.0, 0.0],
        plaster: Surface::PlasterCream,
        timber: Surface::Timber,
        stone_ground: true,
        framed: Some(Brace::Cross),
        stone_windows: false,
        quoins: false,
        bands: false,
        roofing: Surface::Tile,
        pitch: 1.3,
        gable_front: false,
        eave: 0.5,
        stepped: false,
        door: Dr {
            cx: 0.0,
            spec,
            style,
        },
        door_x: 0.28,
        cols: vec![2, 3],
        win: Rect { w: 0.7, h: 1.0 },
        shutters: Some(false),
        boxes: false,
        grilles: true,
        sign: Some(Emblem::Barrel),
        lantern: true,
        pipe: Some(PipeAt::LeftBack),
        oriel: None,
        dormers: 0,
        chimney: Some(0.0),
        bench: false,
        damage: true,
        seed,
    };
    let built = townhouse::build_with(&house, roofed);
    // The audit variants stay unwarped: the warp moves vertices, not the declared fittings.
    let (mut out, lamps) = if warped {
        townhouse::finish(built)
    } else {
        (built.parts, built.lamps)
    };
    let (hw, hd) = (w * 0.5, d * 0.5);
    // Wheel on the right wall: 3.6 m, 20 paddles, two rims, spokes, a timber axle.
    let (r, axle_y, wz) = (1.8f32, 2.15f32, -0.8f32);
    let cx = hw + 0.75;
    let n = 20u32;
    let at = |x: f32, a: f32, rr: f32| v(x, axle_y + rr * a.sin(), wz + rr * a.cos());
    for side in [-0.9f32, 0.9] {
        let x = cx + side;
        for i in 0..n {
            let (a0, a1) = (TAU * i as f32 / n as f32, TAU * (i + 1) as f32 / n as f32);
            let (pa, pb) = (at(x, a0, r - 0.4), at(x, a1, r - 0.4));
            // Neighbouring rim pieces differ in width so their lapped joints share no plane.
            let d = 0.14 - 0.01 * (i % 3) as f32;
            wood(&mut out, Surface::Timber, pa, pb, 0.1, d, Vec3::X, seed + i);
            if matches!(i, 0 | 5) {
                for (k, a) in [a0, a0 + PI].into_iter().enumerate() {
                    let key = seed + 40 + i + 20 * k as u32;
                    let (ha, hb) = (at(x, a, 0.2), at(x, a, r - 0.4));
                    wood(&mut out, Surface::Timber, ha, hb, 0.1, 0.11, Vec3::X, key);
                }
            }
        }
    }
    for i in 0..n {
        let a = TAU * (i as f32 + 0.5) / n as f32;
        let (pa, pb) = (at(cx, a, r - 0.4), at(cx, a, r));
        wood(
            &mut out,
            Surface::Plank,
            pa,
            pb,
            0.05,
            1.8,
            Vec3::X,
            seed + 80 + i,
        );
    }
    let (ax0, ax1) = (v(hw - 0.1, axle_y, wz), v(cx + 1.0, axle_y, wz));
    wood(
        &mut out,
        Surface::Timber,
        ax0,
        ax1,
        0.28,
        0.28,
        Vec3::Y,
        seed + 3,
    );
    // Sluice: a plank trough on posts over the wheel from the back.
    let y_tr = axle_y + r + 0.25;
    for k in 0..4 {
        let z = wz - 3.0 + k as f32 * 0.9;
        let (a, b) = (v(cx - 0.45, 0.0, z), v(cx - 0.45, y_tr - 0.1, z));
        wood(
            &mut out,
            Surface::Timber,
            a,
            b,
            0.16,
            0.16,
            Vec3::X,
            seed + 100 + k,
        );
    }
    let (lo, hi) = (
        v(cx - 0.55, y_tr - 0.1, wz - 3.2),
        v(cx + 0.55, y_tr, wz + 0.1),
    );
    block(&mut out, Surface::Plank, lo, hi, seed + 70);
    for s in [-1.0f32, 1.0] {
        let x = cx + s * 0.5;
        let (lo, hi) = (
            v(x - 0.03, y_tr, wz - 3.2),
            v(x + 0.03, y_tr + 0.3, wz + 0.1),
        );
        block(&mut out, Surface::Plank, lo, hi, seed + 71);
    }
    // Plank quay in front of the house: boards 0.18 wide with 8 mm gaps on beams.
    let (qx0, qx1, qz1) = (-1.6 + (h(5) - 0.5), 3.2, hd + 2.4);
    for i in 0..4 {
        let z = hd + 0.05 + i as f32 * 0.8;
        block(
            &mut out,
            Surface::Timber,
            v(qx0, 0.0, z),
            v(qx1, 0.1, z + 0.14),
            seed + 90 + i,
        );
    }
    let boards = ((qz1 - hd - 0.05) / 0.188) as u32;
    for i in 0..boards {
        let z = hd + 0.05 + i as f32 * 0.188;
        out.on(Surface::Plank)
            .cuboid(v(qx0, 0.1, z), v(qx1, 0.16, z + 0.18), 1.0);
    }
    (out, lamps)
}

pub(super) fn hero(kind: HeroKind, lot: &Lot, seed: u32, roofed: bool) -> (Parts, Vec<Vec3>) {
    hero_with(kind, lot, seed, roofed, roofed)
}

/// `hero` with the roof and the warp chosen apart: the audit builds roofed and unwarped, so the
/// declared fittings stay valid.
pub(super) fn hero_with(
    kind: HeroKind,
    lot: &Lot,
    seed: u32,
    roofed: bool,
    warped: bool,
) -> (Parts, Vec<Vec3>) {
    let (mut p, l) = match kind {
        HeroKind::Rathaus => rathaus(lot, seed, roofed),
        HeroKind::GateTower => gate_tower(lot, seed, roofed),
        HeroKind::Church => church(lot, seed, roofed),
        _ => mill(lot, seed, roofed, warped),
    };
    super::common::strip_ground_faces(&mut p);
    if warped {
        p.1 = crate::kit::Meta::default();
    }
    (p, l)
}
