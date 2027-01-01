//! The four house types of the street (01 section 4 A to D): burgher timber-frame house, stone-ground
//! merchant house, terrace cottage and inn. One builder walks the storeys; each kind is a table of
//! its choices ([`House`]) so the facade, quoins, jetty, frame, windows, doors and roof come from
//! the same parts.
//!
//! Frame of the result: origin in the middle of the ground footprint at ground level, the front
//! facing +Z. A storey may stand in front of the one below (jetty) by `front[k]`, on the right by
//! `right[k]`.

use std::f32::consts::{FRAC_PI_2, PI};

use engine_sdk::{Quat, Vec3};

use crate::kit::facade::common::{WALL_T, rect_poly, v};
use crate::kit::facade::frame::frame;
use crate::kit::facade::jetty::jetty;
use crate::kit::facade::quoin::{Corner, plinth_front, plinth_side, run};
use crate::kit::facade::wall::wall;
use crate::kit::facade::{
    Brace, DoorSpec, DoorStyle, FrameKind, Rect, STEP, ShutterSpec, WallSpec, WindowSpec,
    WindowStyle, default_panes, door_hole, door_styled, shutter, window_styled,
};
use crate::kit::metal::{self, LanternKind};
use crate::kit::town::{Rigid, RoofSpec, TownSpec, roof, warp};
use crate::kit::{Emblem, Parts, RoofShape, Surface, hash01, plants};

use super::common::{Frame, dormer, gable_wall, stepped_gable, strip_ground_faces, strip_plane_x};

/// One window of a wall.
#[derive(Clone)]
pub(crate) struct Win {
    pub cx: f32,
    pub sill: f32,
    pub rect: Rect,
    pub stone: bool,
    pub quarries: bool,
    /// Shutters: `Some(open)`.
    pub shutters: Option<bool>,
    pub boxed: bool,
    pub grille: bool,
    pub seed: u32,
}

/// The stretch of wall along x that a window takes, with its frame and open shutters.
fn win_block(w: &Win) -> (f32, f32) {
    let hw = w.rect.w * 0.5
        + 0.25
        + if w.shutters == Some(true) {
            w.rect.w
        } else {
            0.0
        };
    (w.cx - hw, w.cx + hw)
}

/// The first of `base + offs` where a fitting whose parts span `lo..hi` along x (its bounds, 10 cm
/// of margin added) meets none of `blocks`.
fn clear_x(base: f32, offs: &[f32], blocks: &[(f32, f32)], (lo, hi): (f32, f32)) -> Option<f32> {
    offs.iter().map(|o| base + o).find(|x| {
        blocks
            .iter()
            .all(|b| x + hi + 0.1 < b.0 || x + lo - 0.1 > b.1)
    })
}

/// The door of a wall.
#[derive(Clone)]
pub(crate) struct Dr {
    pub cx: f32,
    pub spec: DoorSpec,
    pub style: DoorStyle,
}

/// A wall to build, in its own frame.
pub(crate) struct WallPlan {
    pub len: f32,
    pub h: f32,
    pub outer: Surface,
    pub timber: Surface,
    pub framed: Option<Brace>,
    pub wins: Vec<Win>,
    pub door: Option<Dr>,
    pub bands: Vec<f32>,
    pub damage: bool,
    pub seed: u32,
    /// Stands on the ground (storey 0).
    pub foot: bool,
}

/// Build a wall with its openings, frame and fittings; `rigid` collects the parts the warp must
/// keep true, as boxes in the wall frame.
pub(crate) fn build_wall(plan: &WallPlan, rigid: &mut Vec<(Vec3, Vec3)>) -> Parts {
    let mut holes: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut frame_rects = Vec::new();
    for w in &plan.wins {
        let (hw, r) = (w.rect.w * 0.5, w.rect);
        holes.push(rect_poly(w.cx - hw, w.sill, w.cx + hw, w.sill + r.h));
        frame_rects.push((w.cx - hw, w.sill, w.cx + hw, w.sill + r.h));
    }
    if let Some(d) = &plan.door {
        let hole = door_hole(d.spec.rect, d.style.head);
        holes.push(hole.iter().map(|p| [p[0] + d.cx, p[1] + STEP]).collect());
        let hw = d.spec.rect.w * 0.5;
        frame_rects.push((d.cx - hw, 0.0, d.cx + hw, STEP + d.spec.rect.h));
    }
    let (mut p, _) = wall(&WallSpec {
        len: plan.len,
        h: plan.h,
        holes,
        outer: plan.outer,
        damage: plan.damage,
        foot: plan.foot,
        bands: plan.bands.clone(),
        seed: plan.seed,
        margin: 0.6
            + plan
                .wins
                .iter()
                .map(|w| {
                    if w.shutters == Some(true) {
                        w.rect.w
                    } else {
                        0.0
                    }
                })
                .fold(0.0, f32::max),
    });
    if let Some(brace) = plan.framed {
        // Framed walls take their timbers round the windows only; a door is in a ground wall.
        let rects: Vec<_> = frame_rects.iter().take(plan.wins.len()).copied().collect();
        frame(
            &mut p,
            plan.timber,
            plan.len,
            plan.h,
            &rects,
            brace,
            plan.seed,
        );
    }
    for w in &plan.wins {
        let spec = WindowSpec {
            rect: w.rect,
            reveal: if w.stone { 0.16 } else { 0.15 },
            panes: default_panes(w.rect),
            quarries: w.quarries,
            seed: w.seed,
        };
        let mut style = WindowStyle::from_seed(w.seed);
        if w.stone {
            style.frame = FrameKind::Stone;
        }
        let win = window_styled(&spec, &style);
        let at = v(w.cx, w.sill, 0.0);
        p.place_at(&win, at);
        if let Some(open) = w.shutters {
            p.place_at(
                &shutter(&ShutterSpec {
                    rect: w.rect,
                    open,
                    seed: w.seed,
                }),
                at,
            );
        }
        if w.boxed {
            let b = plants::window_box(w.rect.w + 0.1, w.seed);
            p.place_at(&b, v(w.cx, w.sill - 0.28, 0.0));
        }
        if w.grille {
            let g = metal::window_grille(w.rect.w + 0.16, w.rect.h + 0.1, w.seed);
            // 1.2 cm proud, off the plane of the stone frame's face.
            p.place_at(&g, v(w.cx - w.rect.w * 0.5 - 0.08, w.sill - 0.05, 0.012));
        }
        let hw = w.rect.w * 0.5
            + 0.3
            + if w.shutters == Some(true) {
                w.rect.w
            } else {
                0.0
            };
        rigid.push((
            v(w.cx - hw, w.sill - 0.35, -1.25),
            v(w.cx + hw, w.sill + w.rect.h + 0.5, 0.45),
        ));
        let (b0, b1) = win_block(w);
        p.keepout(
            v(b0, w.sill - 0.1, -0.3),
            v(b1, w.sill + w.rect.h + 0.25, 0.3),
        );
    }
    if let Some(d) = &plan.door {
        p.place_at(&door_styled(&d.spec, &d.style), v(d.cx, STEP, 0.0));
        let hw = d.spec.rect.w * 0.5 + 0.35;
        p.keepout(
            v(d.cx - hw + 0.15, 0.0, -0.3),
            v(d.cx + hw - 0.15, STEP + d.spec.rect.h + 0.3, 0.3),
        );
        rigid.push((
            v(d.cx - hw, 0.0, -1.2),
            v(d.cx + hw, STEP + d.spec.rect.h + 0.6, 0.55),
        ));
    }
    p
}

/// The choices that make a kind of house.
pub(crate) struct House {
    pub w: f32,
    pub d: f32,
    /// Heights of the storeys, bottom first.
    pub storeys: Vec<f32>,
    /// How far each storey's front stands in front of the ground storey's.
    pub front: Vec<f32>,
    /// How far each storey's right wall stands right of the ground storey's.
    pub right: Vec<f32>,
    pub plaster: Surface,
    pub timber: Surface,
    pub stone_ground: bool,
    pub framed: Option<Brace>,
    pub stone_windows: bool,
    pub quoins: bool,
    pub bands: bool,
    pub roofing: Surface,
    pub pitch: f32,
    pub gable_front: bool,
    pub eave: f32,
    pub stepped: bool,
    pub door: Dr,
    /// Where the door stands along the front, 0 to 1.
    pub door_x: f32,
    pub cols: Vec<u32>,
    pub win: Rect,
    pub shutters: Option<bool>,
    pub boxes: bool,
    pub grilles: bool,
    pub sign: Option<Emblem>,
    pub lantern: bool,
    pub pipe: Option<PipeAt>,
    /// Centre of an oriel on the first upper storey, from the middle of the front.
    pub oriel: Option<f32>,
    pub dormers: u32,
    pub chimney: Option<f32>,
    pub bench: bool,
    pub damage: bool,
    pub seed: u32,
}

/// Where the rainwater pipe runs.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum PipeAt {
    FrontLeft,
    RightFront,
    LeftBack,
}

/// A built house: parts (unwarped, with the metadata of its fittings), the rigid boxes in house
/// coordinates, lantern flame positions, and the nominal [`TownSpec`] for the warp.
pub(crate) struct Built {
    pub parts: Parts,
    pub rigid: Vec<Rigid>,
    pub lamps: Vec<Vec3>,
    pub spec: TownSpec,
}

/// [`build`] with or without the roof of `town::roof` (the audit builds without it).
pub(crate) fn build_with(h: &House, roofed: bool) -> Built {
    let mut out = Parts::new();
    let mut rigid: Vec<Rigid> = Vec::new();
    let mut lamps: Vec<Vec3> = Vec::new();
    let t = WALL_T;
    let (x0, zb) = (-h.w * 0.5, -h.d * 0.5);
    let n = h.storeys.len();
    let mut y0 = 0.0;
    let mut ys = Vec::new();
    let mut top_front = h.d * 0.5;
    let mut top_right = h.w * 0.5;
    // Where the openings (with open shutters and frames) stand along each wall, so a pipe, a
    // lantern or a sign is hung in a clear stretch of wall: along the front from `x0`, along the
    // right wall from the front corner, along the left wall from the back corner.
    let mut front_blocks: Vec<(f32, f32)> = Vec::new();
    let mut right_blocks: Vec<(f32, f32)> = Vec::new();
    let mut left_blocks: Vec<(f32, f32)> = Vec::new();
    // The corners are blocked too: a bracket plate there would share a plane with the side wall.
    let mut ground_blocks: Vec<(f32, f32)> = vec![
        (f32::MIN, x0 + 0.3),
        (h.w * 0.5 + h.right[0] - 0.3, f32::MAX),
    ];
    for k in 0..n {
        let hk = h.storeys[k];
        ys.push(y0);
        let zf = h.d * 0.5 + h.front[k];
        let x1 = h.w * 0.5 + h.right[k];
        top_front = zf;
        top_right = x1;
        let front_len = x1 - x0;
        let side_len = (zf - t) - (zb + t);
        let masonry = k == 0 && h.stone_ground;
        let outer = if masonry { Surface::Ashlar } else { h.plaster };
        let framed = if k > 0 { h.framed } else { None };
        let seed = h.seed.wrapping_mul(31).wrapping_add(k as u32 * 977);
        let bands = if h.bands && k + 1 < n {
            vec![hk - 0.16]
        } else {
            vec![]
        };
        // Front wall: door and windows on the ground storey, a row of windows above.
        let mut wins: Vec<Win> = Vec::new();
        let mk = |cx: f32, sill: f32, rect: Rect, i: u32| Win {
            cx,
            sill,
            rect,
            stone: h.stone_windows,
            quarries: h.stone_windows,
            shutters: if framed.is_some() { None } else { h.shutters },
            boxed: h.boxes && k <= 1 && !h.stone_windows,
            grille: h.grilles && k == 0,
            seed: seed.wrapping_add(i * 13),
        };
        let ncol = h.cols[k.min(h.cols.len() - 1)];
        let door = (k == 0).then(|| Dr {
            cx: (front_len * h.door_x).clamp(1.0, front_len - 1.0),
            ..h.door.clone()
        });
        let rect = h.win;
        // A stone lintel stands 0.35 over the head: keep it under the storey's top.
        let sill_up = (hk - h.win.h - 0.4).clamp(0.5, 0.9);
        let sill = if k == 0 { STEP + 0.95 } else { sill_up };
        for i in 0..ncol {
            let cx = front_len * (i as f32 + 0.5) / ncol as f32;
            if let Some(d) = &door
                && (cx - d.cx).abs() < d.spec.rect.w * 0.5 + rect.w * 0.5 + 0.55
            {
                continue;
            }
            if let (1, Some(ox)) = (k, h.oriel)
                && (x0 + cx - ox).abs() < 1.7
            {
                continue;
            }
            wins.push(mk(cx, sill, rect, i));
        }
        for w in &wins {
            let b = win_block(w);
            front_blocks.push(b);
            if k == 0 {
                ground_blocks.push((b.0 + x0, b.1 + x0));
            }
        }
        if let Some(d) = &door {
            let hw = d.spec.rect.w * 0.5 + 0.2;
            front_blocks.push((d.cx - hw, d.cx + hw));
            ground_blocks.push((x0 + d.cx - hw, x0 + d.cx + hw));
        }
        if let (1, Some(ox)) = (k, h.oriel) {
            front_blocks.push((ox - x0 - 1.4, ox - x0 + 1.4));
        }
        let plan = WallPlan {
            len: front_len,
            h: hk,
            outer,
            timber: h.timber,
            framed,
            wins,
            door,
            bands: bands.clone(),
            damage: h.damage && !masonry,
            foot: k == 0,
            seed,
        };
        let mut boxes = Vec::new();
        let front = Frame {
            yaw: 0.0,
            at: v(x0, y0, zf),
        };
        let part = build_wall(&plan, &mut boxes);
        front.put(&mut out, &part);
        rigid.extend(boxes.iter().map(|b| front.rigid(b.0, b.1)));
        if let (1, Some(ox)) = (k, h.oriel) {
            let lit = hash01(h.seed, 77) < 0.7;
            let o = crate::kit::facade::bay::oriel(2.2, 0.55, h.seed, lit, h.plaster, h.timber);
            out.place_at(&o, v(ox, y0 + 0.14, zf));
            rigid.push(Rigid {
                at: v(ox, y0 + 1.2, zf + 0.3),
                lo: v(ox - 1.35, y0 - 0.75, zf - 0.1),
                hi: v(ox + 1.35, y0 + 3.1, zf + 0.75),
            });
        }
        let door_cx = plan.door.as_ref().map(|d| x0 + d.cx);
        // Sides and back: one window per storey on a long side, none on the back.
        for (yaw, at, len, is_side) in [
            (FRAC_PI_2, v(x1, y0, zf - t), side_len, true),
            (PI, v(x1, y0, zb), front_len, false),
            (-FRAC_PI_2, v(x0, y0, zb + t), side_len, true),
        ] {
            // End walls are not blank: a window about every 2.8 m, never in a line with its
            // neighbour above (the column is hashed, so floors do not align like a stack of
            // boxes), a storey now and then left without, some shuttered. The back wall, seen down the lanes,
            // is dressed the same way, a little sparser.
            let ww = h.win.w;
            let cols = if len < 2.8 {
                0
            } else {
                (((len - 1.6) / 2.8).round() as u32).clamp(1, 4)
            };
            let sill = if k == 0 {
                STEP + 0.95
            } else {
                (hk - h.win.h - 0.4).clamp(0.5, 0.9)
            };
            let wins: Vec<Win> = (0..cols)
                .filter_map(|i| {
                    let key = seed.wrapping_add(500 + yaw as u32 + 31 * i);
                    let pitch = len / cols as f32;
                    let jit = (hash01(key, 1) - 0.5) * 0.4 * pitch;
                    let cx = (pitch * (i as f32 + 0.5) + jit)
                        .clamp(1.0 + ww * 0.5, len - 1.0 - ww * 0.5);
                    // The back and the top storeys of a side lose a window now and then.
                    let skip = if is_side { 0.1 } else { 0.25 };
                    (hash01(key, 2) >= skip).then(|| Win {
                        cx,
                        sill,
                        rect: h.win,
                        stone: false,
                        quarries: false,
                        shutters: if framed.is_some() || hash01(key, 3) < 0.45 {
                            None
                        } else {
                            h.shutters
                        },
                        boxed: false,
                        grille: false,
                        seed: key,
                    })
                })
                .collect();
            for w in &wins {
                let b = win_block(w);
                if yaw > 0.0 && is_side {
                    right_blocks.push((b.0 - h.front[k], b.1 - h.front[k]));
                } else if is_side {
                    left_blocks.push(b);
                }
            }
            let plan = WallPlan {
                len,
                h: hk,
                outer,
                timber: h.timber,
                framed: if is_side { framed } else { None },
                wins,
                door: None,
                bands: bands.clone(),
                // Patches cost triangles (every dressed one is a recess with relief): the side walls
                // of the ground storey, where the foot and corner patches are seen from the street.
                damage: is_side && k == 0 && !masonry && h.damage,
                foot: k == 0,
                seed: seed.wrapping_add(7 + 977 * (yaw as u32)),
            };
            let mut boxes = Vec::new();
            let f = Frame { yaw, at };
            let part = build_wall(&plan, &mut boxes);
            f.put(&mut out, &part);
            rigid.extend(boxes.iter().map(|b| f.rigid(b.0, b.1)));
        }
        // Quoins up the front corners of a plastered storey (a framed one has posts instead).
        if h.quoins && framed.is_none() && !masonry {
            run(&mut out, Corner::Left, x0, zf, y0, y0 + hk, seed);
            run(&mut out, Corner::Right, x1, zf, y0, y0 + hk, seed + 1);
        }
        // The overhang above the storey below.
        if k > 0 {
            let zp = h.d * 0.5 + h.front[k - 1];
            let j = zf - zp;
            if j > 0.05 {
                jetty(
                    &mut out,
                    h.timber,
                    x0,
                    h.w * 0.5 + h.right[k - 1],
                    zp,
                    y0,
                    j,
                    seed,
                );
            }
            let rp = h.w * 0.5 + h.right[k - 1];
            let jr = x1 - rp;
            if jr > 0.05 {
                // The right-hand overhang: the same parts in the frame of the right wall.
                let mut local = Parts::new();
                jetty(&mut local, h.timber, 0.0, side_len, 0.0, y0, jr, seed + 3);
                Frame {
                    yaw: FRAC_PI_2,
                    at: v(rp, 0.0, zf - t),
                }
                .put(&mut out, &local);
            }
        }
        y0 += hk;
        let _ = door_cx;
    }
    let top = y0;
    // Plinth and kerb round the ground storey.
    let door_gap = {
        let hw = h.door.spec.rect.w * 0.5 + 0.35;
        let cx = x0 + (h.w * h.door_x).clamp(1.0, h.w - 1.0);
        Some((cx - hw, cx + hw))
    };
    plinth_front(&mut out, x0, h.w * 0.5, h.d * 0.5, 0.6, door_gap, h.seed);
    plinth_side(&mut out, zb, h.d * 0.5, h.w * 0.5, 1.0, 0.6, h.seed + 1);
    plinth_side(&mut out, zb, h.d * 0.5, x0, -1.0, 0.6, h.seed + 2);
    // Roof over the top storey.
    let (xr, zr) = (top_right - x0, top_front - zb);
    let (cx, cz) = ((x0 + top_right) * 0.5, (zb + top_front) * 0.5);
    let shape = RoofShape::Gable;
    let (rw, rd) = if h.gable_front { (zr, xr) } else { (xr, zr) };
    let rs = RoofSpec {
        shape,
        w: rw,
        d: rd,
        y: top,
        pitch: h.pitch,
        surface: h.roofing,
        plaster: h.plaster,
        timber: h.timber,
        chimney: h.chimney,
        dormers: 0,
        zwerch: None,
        seed: h.seed,
        gable_window: false,
        eave: h.eave,
    };
    let mut r = Parts::new();
    if roofed {
        roof(&mut r, &rs);
    }
    if h.gable_front {
        // The roof builder's own front gable face is replaced by one with a window in it.
        let plane = -rw * 0.5;
        for s in [h.plaster, h.timber] {
            if let Some(m) = r.0.get_mut(&s) {
                strip_plane_x(m, plane);
            }
        }
    }
    if h.gable_front {
        out.place(&r, Quat::from_rotation_y(FRAC_PI_2), v(cx, 0.0, cz));
        let (span, wall_top) = (xr * 0.5, top);
        let (at, win_spec, style) = if h.stepped {
            let wr = Rect { w: 0.8, h: 1.3 };
            let at = stepped_gable(
                &mut out,
                h.plaster,
                span,
                wall_top,
                top_front,
                h.pitch,
                (wr.w, wr.h),
                h.seed,
            );
            (
                at,
                WindowSpec {
                    rect: wr,
                    reveal: 0.16,
                    panes: (1, 1),
                    quarries: true,
                    seed: h.seed + 4,
                },
                FrameKind::Stone,
            )
        } else {
            let wr = Rect { w: 0.6, h: 0.9 };
            let at = gable_wall(
                &mut out,
                h.plaster,
                h.framed.map(|_| h.timber),
                (span, wall_top, top_front, h.pitch),
                (wr.w, wr.h),
                h.seed,
            );
            (
                at,
                WindowSpec {
                    rect: wr,
                    reveal: 0.15,
                    panes: default_panes(wr),
                    quarries: false,
                    seed: h.seed + 4,
                },
                FrameKind::Timber,
            )
        };
        let mut st = WindowStyle::from_seed(h.seed + 4);
        st.frame = style;
        out.place_at(&window_styled(&win_spec, &st), v(cx, at.y, at.z));
        rigid.push(Rigid {
            at: v(cx, at.y + 0.6, at.z),
            lo: v(cx - 0.8, at.y - 0.3, at.z - 1.25),
            hi: v(cx + 0.8, at.y + win_spec.rect.h + 0.3, at.z + 0.3),
        });
    } else {
        out.place(&r, Quat::IDENTITY, v(cx, 0.0, cz));
    }
    // Dormers on the front slope of an eave-front roof.
    if !h.gable_front && h.dormers > 0 {
        let rr = zr * 0.5;
        let th = 0.16;
        let slope = |z: f32| top + th + (rr - (z - cz)) * h.pitch;
        for i in 0..h.dormers {
            let x = cx + (xr - 1.2) * ((i as f32 + 0.5) / h.dormers as f32 - 0.5);
            let zf = cz + rr - 0.75;
            let mut d = Parts::new();
            dormer(
                &mut d,
                1.0,
                zf,
                slope(zf),
                h.pitch,
                h.plaster,
                h.timber,
                h.roofing,
                h.seed + i,
            );
            out.place_at(&d, v(x, 0.0, 0.0));
            rigid.push(Rigid {
                at: v(x, slope(zf) + 0.5, zf),
                lo: v(x - 0.65, slope(zf) - 0.2, zf - 1.3),
                hi: v(x + 0.65, slope(zf) + 1.6, zf + 0.4),
            });
        }
    }
    // Fittings on the ground front: sign, lantern, downpipe.
    let (gx0, gzf) = (x0, h.d * 0.5);
    let door_x = gx0 + (h.w * h.door_x).clamp(1.0, h.w - 1.0);
    let mut sign_x = None;
    if let Some(e) = h.sign {
        let s = metal::sign(e, h.seed);
        let side = if door_x < 0.0 { 1.0 } else { -1.0 };
        // Hung clear of the bressumer above it, not through it.
        let ceiling = h.storeys[0]
            - if h.front.get(1).is_some_and(|f| *f > 0.05) {
                0.34
            } else {
                0.1
            };
        let y = (ceiling - s.bounds().1.y).min(2.55);
        // In a clear stretch of the ground front (bracket arm and board), or none.
        if let Some(sx) = clear_x(
            door_x,
            &[side * 1.5, side * 1.9, -side * 1.6, -side * 2.0],
            &ground_blocks,
            (s.bounds().0.x, s.bounds().1.x),
        ) {
            sign_x = Some((sx + s.bounds().0.x, sx + s.bounds().1.x));
            out.place_at(&s, v(sx, y, gzf));
        }
    }
    if h.bench {
        // A bench against the wall beside the door: seat and two legs of oak.
        let side = if door_x < 0.0 { 1.0 } else { -1.0 };
        let bx = door_x + side * 1.55;
        let b = out.on(Surface::Plank);
        b.cuboid(
            v(bx - 0.65, 0.42, gzf + 0.05),
            v(bx + 0.65, 0.46, gzf + 0.45),
            0.5,
        );
        for s in [-1.0f32, 1.0] {
            b.cuboid(
                v(bx + s * 0.58 - 0.03, 0.0, gzf + 0.08),
                v(bx + s * 0.58 + 0.03, 0.42, gzf + 0.42),
                0.5,
            );
        }
    }
    if h.lantern {
        let side = if door_x < 0.0 { -1.0 } else { 1.0 };
        let l = metal::lantern(LanternKind::Wall);
        // Bracket arm and lamp, by their bounds: never over a window, its shutters or the sign.
        let mut blocks = ground_blocks.clone();
        blocks.extend(sign_x);
        if let Some(x) = clear_x(
            door_x,
            &[
                side * 1.0,
                side * 1.25,
                -side * 1.0,
                -side * 1.25,
                side * 1.5,
            ],
            &blocks,
            (l.bounds().0.x, l.bounds().1.x),
        ) {
            let at = v(x, 2.5, gzf);
            out.place_at(&l, at);
            lamps.push(at + v(0.0, -0.2, 0.3));
        }
    }
    if let Some(p) = h.pipe {
        let wall_top = top - 0.1;
        let (frame, blocks, wall_len, glen) = match p {
            PipeAt::FrontLeft => (
                Frame {
                    yaw: 0.0,
                    at: v(x0, 0.0, top_front),
                },
                &front_blocks,
                top_right - x0,
                (top_right - x0 - 0.9).max(1.0),
            ),
            PipeAt::RightFront => (
                Frame {
                    yaw: FRAC_PI_2,
                    at: v(top_right, 0.0, h.d * 0.5 - t),
                },
                &right_blocks,
                h.d,
                (h.d - 0.9).max(1.0),
            ),
            PipeAt::LeftBack => (
                Frame {
                    yaw: -FRAC_PI_2,
                    at: v(x0, 0.0, zb + t),
                },
                &left_blocks,
                h.d,
                (h.d - 0.9).max(1.0),
            ),
        };
        // The pipe (and its clips) hang in a stretch of wall with no window, shutter or door
        // in front of it: the first such place from the corner, none if the wall has none.
        let offs: Vec<f32> = (0..)
            .map(|i| 0.45 + 0.05 * i as f32)
            .take_while(|o| *o < wall_len - 0.45)
            .collect();
        if let Some(off) = clear_x(0.0, &offs, blocks, (-0.12, 0.12)) {
            let mut local = Parts::new();
            local.place_at(
                &metal::downpipe(wall_top - 0.15, h.seed),
                v(off, wall_top, 0.0),
            );
            local.place_at(
                &metal::gutter(glen.min(wall_len - off - 0.45).max(1.0), h.seed),
                v(off, wall_top, 0.0),
            );
            frame.put(&mut out, &local);
        }
    }
    let spec = TownSpec {
        width: h.w,
        depth: top_front - zb,
        floors: n as u32,
        ground: h.storeys[0],
        storey: h.storeys.get(1).copied().unwrap_or(2.5),
        jetty: 0.0,
        pitch: h.pitch,
        gable_front: h.gable_front,
        wing: None,
        bulge: (0.08 + 0.12 * hash01(h.seed, 30)) * crate::kit::town::CROOKED,
        stone_ground: h.stone_ground,
        masonry_to: if h.stone_ground { h.storeys[0] } else { 0.0 },
        skew: 0.0,
        seed: h.seed,
        ..TownSpec::from_seed(h.seed, h.w, h.d, n as u32)
    };
    let _ = ys;
    strip_ground_faces(&mut out);
    Built {
        parts: out,
        rigid,
        lamps,
        spec,
    }
}

/// Warp the house as an old one and return it with its lamps.
pub(crate) fn finish(mut b: Built) -> (Parts, Vec<Vec3>) {
    // `warp` leaves the faces that look at the house's middle unsplit, and its bulge would open
    // cracks between them and the bulged faces they border: split them the same way first.
    for (s, m) in &mut b.parts.0 {
        if !matches!(s, Surface::Tile | Surface::Slate | Surface::Thatch) {
            crate::kit::town::subdivide(m, 1.5, &|_, _| false);
        }
    }
    warp(&mut b.parts, &b.spec, &b.rigid);
    // The fittings' declarations were made before the walls moved.
    b.parts.1 = crate::kit::Meta::default();
    (b.parts, b.lamps)
}
