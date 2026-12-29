//! Metalwork, drainage, signs and lamps (village redesign, WP3). Owner: WP3 (`kit/metal/*`).
//!
//! Local frame: the wall is the plane z = 0 and the part stands in front of it (+Z out of the
//! wall, +Y up, metres). A gutter runs along +X, a downpipe hangs from y = 0 (the top of its hopper)
//! down to y = -h (the ground), brackets start at the wall plate. Parts declare their free ends and
//! hang points through `Parts::end` and `Parts::hang` so the audit (R4, R5) can check them.
//!
//! Surfaces: pipes, gutters, hoppers and shoes are `PaintedIron` (charcoal paint, R12); everything
//! forged or cast (clips, brackets, straps, lantern cages, chains) is `Iron`. Glazing is `Glass`,
//! the flame is `Fire`, the inside of a hopper is `Soot`.

mod bracket;
mod chain;
mod drain;
mod grille;
mod lantern;
mod sign;

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_sdk::{Quat, Vec3};

use super::audit::{Check, Finding, SizeBand, Subject};
use super::{Emblem, MeshBuilder, Parts, Surface, Terminal};

pub use grille::window_grille;

/// Wall bracket types (R13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BracketKind {
    /// A scrolled bracket for a hanging sign.
    Sign,
    /// A plain bracket for a wall lantern.
    Lantern,
    /// A pipe clip (standoff 3 to 4 cm).
    PipeClip,
    /// A gutter hanger.
    GutterHanger,
}

/// Lamp types (R15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanternKind {
    /// A cage lantern on a wall bracket (2.6 m).
    Wall,
    /// A fluted post lamp for the square edge and the bridges.
    Post,
}

/// Door hardware sets (R14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareKind {
    /// Strap hinges, ring handle, keyhole plate.
    Ring,
    /// Strap hinges, latch, keyhole plate.
    Latch,
    /// Strap hinges and a knocker.
    Knocker,
}

/// A half-round gutter `len` metres long with end caps and hangers every 0.9 m (R11).
#[must_use]
pub fn gutter(len: f32, seed: u32) -> Parts {
    drain::gutter(len, seed)
}

/// A downpipe `h` metres tall: hopper head, collars, clips every 1.2 to 1.5 m, shoe (R11).
#[must_use]
pub fn downpipe(h: f32, seed: u32) -> Parts {
    drain::downpipe(h, seed)
}

/// A bracket of `kind`: flat bar, scroll, plates with rivets (R13).
#[must_use]
pub fn bracket(kind: BracketKind, seed: u32) -> Parts {
    bracket::bracket(kind, seed)
}

/// A lantern of `kind`: cage, glass, small glow core (R15).
#[must_use]
pub fn lantern(kind: LanternKind) -> Parts {
    lantern::lantern(kind)
}

/// A hanging sign: bracket, two chains, board with the cell of `emblem` (R29). The painted front
/// (`Surface::SignBoard`) maps the whole of one 256 px emblem cell (`texgen::emblems::render_cell`)
/// over its face, so a material per emblem (or an atlas lookup by `cell_uv`) binds it.
#[must_use]
pub fn sign(emblem: Emblem, seed: u32) -> Parts {
    sign::sign(emblem, seed)
}

/// A chain of `len` metres hanging from y = 0, links 25 mm (R13).
#[must_use]
pub fn chain(len: f32) -> Parts {
    chain::chain(len)
}

/// Hinge straps, handle and keyhole plate for a door leaf of 1.0 x 2.1 m (used by `facade::door`).
/// The leaf's outer face is z = 0, its hinge edge x = 0, its floor y = 0.
#[must_use]
pub fn door_hardware(kind: HardwareKind) -> Parts {
    bracket::door_hardware(kind)
}

/// The texture tile of every iron surface (section F: 0.5 m at 256 px).
pub(crate) const TILE: f32 = 0.5;

/// A domed rivet or stud head of radius `r` at `at`, facing `dir`.
pub(crate) fn rivet(m: &mut MeshBuilder, at: Vec3, dir: Vec3, r: f32) {
    let profile: Vec<[f32; 2]> = (0..=3)
        .map(|k| {
            let a = FRAC_PI_2 * k as f32 / 3.0;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    let mut head = MeshBuilder::new();
    head.revolve(Vec3::ZERO, &profile, 8, TILE);
    m.append(&head, Quat::from_rotation_arc(Vec3::Y, dir), at);
}

/// A closed ring of wire radius `wire` round `centre`, spanned by the unit vectors `axes`, with
/// radii `radius` along them, `n` points around the ring and `sides` around the wire.
pub(crate) fn wire_ring(
    m: &mut MeshBuilder,
    centre: Vec3,
    axes: (Vec3, Vec3),
    radius: (f32, f32),
    wire: f32,
    (n, sides): (u32, u32),
) {
    let path: Vec<Vec3> = (0..=n)
        .map(|k| {
            let a = TAU * k as f32 / n as f32;
            centre + axes.0 * (radius.0 * a.cos()) + axes.1 * (radius.1 * a.sin())
        })
        .collect();
    m.tube(&path, wire, sides, TILE);
}

/// Points of a spiral in the plane x = `x` (z to the right, y up) round the centre (`cy`, `cz`):
/// the radius runs from `r.0` to `r.1` while the angle runs from `a0` through `turns` full turns
/// (negative turns go clockwise, so a start at 90 degrees moves towards +z).
pub(crate) fn spiral(
    x: f32,
    (cy, cz): (f32, f32),
    r: (f32, f32),
    a0: f32,
    turns: f32,
    per_turn: u32,
) -> Vec<Vec3> {
    let n = (turns.abs() * per_turn as f32).ceil().max(1.0) as u32;
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let a = a0 + TAU * turns * t;
            let rad = r.0 + (r.1 - r.0) * t;
            Vec3::new(x, cy + rad * a.sin(), cz + rad * a.cos())
        })
        .collect()
}

/// A flat bar, `width` across the plane of the curve and `thick` perpendicular to it (bent flat,
/// as a smith bends a scroll), along `path`.
pub(crate) fn flat_bar(m: &mut MeshBuilder, path: &[Vec3], width: f32, thick: f32) {
    let (t, w) = (thick * 0.5, width * 0.5);
    m.sweep(path, &[[-t, -w], [t, -w], [t, w], [-t, w]], TILE);
}

/// A cubic Bezier of `n` segments.
pub(crate) fn bezier(p: [Vec3; 4], n: u32) -> Vec<Vec3> {
    (0..=n)
        .map(|k| {
            let t = k as f32 / n as f32;
            let s = 1.0 - t;
            p[0] * (s * s * s)
                + p[1] * (3.0 * s * s * t)
                + p[2] * (3.0 * s * t * t)
                + p[3] * (t * t * t)
        })
        .collect()
}

/// A wall plate (1.85 cm thick, its back 6 mm inside the wall, its face 2.5 mm clear of a 1 cm
/// plaster patch) centred on `at` with four domed
/// rivets, declared as a fixing against the wall.
pub(crate) fn wall_plate(p: &mut Parts, at: Vec3, half: f32) {
    let m = p.on(Surface::Iron);
    m.cuboid(
        at + Vec3::new(-half, -half, -0.006),
        at + Vec3::new(half, half, 0.0125),
        TILE,
    );
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        rivet(
            m,
            at + Vec3::new(sx * half * 0.62, sy * half * 0.62, 0.0125),
            Vec3::Z,
            0.008,
        );
    }
    p.hang(at, -Vec3::Z);
    p.mount(at);
}

/// A finial ball of radius `r` closing a bar that ends at `at` and leaves along `dir`.
pub(crate) fn finial(p: &mut Parts, at: Vec3, dir: Vec3, r: f32) {
    let profile: Vec<[f32; 2]> = (0..=6)
        .map(|k| {
            let a = -FRAC_PI_2 + PI * k as f32 / 6.0;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    let mut ball = MeshBuilder::new();
    ball.revolve(Vec3::ZERO, &profile, 8, TILE);
    let c = at + dir * (r * 0.5);
    p.on(Surface::Iron).append(&ball, Quat::IDENTITY, c);
    p.end(c + dir * r, dir, Some(Terminal::Finial));
}

fn finding(rule: &'static str, what: String) -> Finding {
    Finding { rule, what }
}

/// Centres of the groups of triangles of `surface` that lie within `gap` of each other along
/// `axis` (0 = x, 1 = y): the clips of a pipe, the hangers of a gutter.
fn clusters(parts: &Parts, surface: Surface, axis: usize, gap: f32) -> Vec<f32> {
    let Some(m) = parts.0.get(&surface) else {
        return vec![];
    };
    let mut c: Vec<f32> = m
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            t.iter()
                .map(|&i| m.vertices[i as usize].position[axis])
                .sum::<f32>()
                / 3.0
        })
        .collect();
    c.sort_by(f32::total_cmp);
    let mut groups: Vec<(f32, f32)> = Vec::new();
    for v in c {
        match groups.last_mut() {
            Some((_, hi)) if v - *hi <= gap => *hi = v,
            _ => groups.push((v, v)),
        }
    }
    groups.iter().map(|(lo, hi)| 0.5 * (lo + hi)).collect()
}

/// R11: a downpipe is clipped every 1.0 to 1.5 m, ends in a shoe and starts in a hopper; a gutter
/// is closed by two end caps and hung at most every 0.9 m.
fn drainage(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    if s.name.starts_with("downpipe") {
        let ys = clusters(&s.parts, Surface::Iron, 1, 0.12);
        if ys.is_empty() {
            out.push(finding("R11", "no wall clips".into()));
        }
        for w in ys.windows(2) {
            let d = w[1] - w[0];
            if !(0.98..=1.52).contains(&d) {
                out.push(finding("R11", format!("clips {d:.2} m apart")));
            }
        }
        let shoes = s
            .parts
            .1
            .ends
            .iter()
            .filter(|e| e.terminal == Some(Terminal::Shoe))
            .count();
        if shoes != 1 {
            out.push(finding("R4", format!("{shoes} shoes, needs one")));
        }
        if !s.parts.0.contains_key(&Surface::Soot) {
            out.push(finding("R11", "no hopper head".into()));
        }
    }
    if s.name.starts_with("gutter") {
        let caps = s
            .parts
            .1
            .ends
            .iter()
            .filter(|e| e.terminal == Some(Terminal::Cap))
            .count();
        if caps != 2 {
            out.push(finding("R4", format!("{caps} end caps, needs two")));
        }
        let (lo, hi) = s.parts.bounds();
        let mut at = vec![lo.x];
        at.extend(clusters(&s.parts, Surface::Iron, 0, 0.1));
        at.push(hi.x);
        for w in at.windows(2) {
            if w[1] - w[0] > 0.9 {
                out.push(finding(
                    "R11",
                    format!("hangers {:.2} m apart", w[1] - w[0]),
                ));
            }
        }
    }
    out
}

/// R13 and R29: a sign is fixed with two plates and carries a board whose front maps the whole of
/// one emblem cell (never a blank panel).
fn sign_checks(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    if !s.name.starts_with("sign") {
        return out;
    }
    let plates = s.parts.1.hangs.iter().filter(|c| c.dir.z < -0.9).count();
    if plates < 2 {
        out.push(finding("R13", format!("{plates} wall fixings, needs two")));
    }
    match s.parts.0.get(&Surface::SignBoard) {
        None => out.push(finding("R29", "no painted board".into())),
        Some(m) => {
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
            for v in &m.vertices {
                for k in 0..2 {
                    lo[k] = lo[k].min(v.uv[k]);
                    hi[k] = hi[k].max(v.uv[k]);
                }
            }
            // One whole cell of the emblem atlas: a cell wide and on a cell boundary.
            let cell = [
                1.0 / crate::texgen::emblems::COLUMNS as f32,
                1.0 / crate::texgen::emblems::ROWS as f32,
            ];
            let span = [hi[0] - lo[0], hi[1] - lo[1]];
            let on_grid =
                (0..2).all(|k| ((lo[k] / cell[k]).round() * cell[k] - lo[k]).abs() < 1e-3);
            if (0..2).any(|k| (span[k] - cell[k]).abs() > 1e-3) || !on_grid {
                out.push(finding(
                    "R29",
                    format!("board maps {span:.3?} from {lo:.3?}, not one whole atlas cell"),
                ));
            }
        }
    }
    out
}

/// R15: a lantern has glazing and a small flame, not a glowing box.
fn lantern_checks(s: &Subject) -> Vec<Finding> {
    let mut out = Vec::new();
    if !(s.name.starts_with("lantern") || s.name.starts_with("post lamp")) {
        return out;
    }
    if s.parts
        .0
        .get(&Surface::Glass)
        .is_none_or(MeshBuilder::is_empty)
    {
        out.push(finding("R15", "no glazing".into()));
    }
    match s.parts.0.get(&Surface::Fire) {
        None => out.push(finding("R15", "no flame".into())),
        Some(f) => {
            let (lo, hi) = f.bounds();
            let e = (hi - lo).max_element();
            let (clo, chi) = s.parts.bounds();
            if e > 0.12 || e > 0.25 * (chi - clo).y {
                out.push(finding("R15", format!("flame {e:.2} m is the whole cage")));
            }
        }
    }
    out
}

/// WP3's checks for the audit registry (R4 ends, R11 spacing, R13, R15, R29).
#[must_use]
pub fn checks() -> Vec<Check> {
    let c = |rule, name, run| Check { rule, name, run };
    vec![
        c("R11", "drainage: clips, hangers, shoe, caps", drainage),
        c("R29", "signs: fixings and emblem cell", sign_checks),
        c("R15", "lanterns: glazing and a small flame", lantern_checks),
    ]
}

/// The wall of a house front, for a part to hang on: its face is the plane z = 0.
pub(crate) fn test_wall() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Plaster)
        .cuboid(Vec3::new(-4.0, -9.0, -0.3), Vec3::new(4.0, 4.0, 0.0), 1.0);
    p
}

/// A door leaf with its face at z = 0 (x 0 to 1, y 0 to 2.1), for door hardware.
fn door_leaf() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Plank)
        .cuboid(Vec3::new(0.0, 0.0, -0.04), Vec3::new(1.0, 2.1, 0.0), 1.0);
    p
}

/// The ground under a post lamp: its top is the plane y = 0.
fn ground() -> Parts {
    let mut p = Parts::new();
    p.on(Surface::Paving)
        .cuboid(Vec3::new(-2.0, -0.3, -2.0), Vec3::new(2.0, 0.0, 2.0), 1.0);
    p
}

/// WP3's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let on = |name: &str, parts: Parts, context: Parts| Subject {
        context: Some(context),
        ..Subject::new(name, parts)
    };
    let mut v = Vec::new();
    for (i, len) in [1.4f32, 3.2, 6.5].into_iter().enumerate() {
        v.push(on(
            &format!("gutter {len}"),
            gutter(len, i as u32),
            test_wall(),
        ));
    }
    for (i, h) in [1.6f32, 3.0, 4.2, 6.5].into_iter().enumerate() {
        let mut s = on(&format!("downpipe {h}"), downpipe(h, i as u32), test_wall());
        s.size = Some(SizeBand::DOWNPIPE);
        v.push(s);
    }
    for kind in [
        BracketKind::Sign,
        BracketKind::Lantern,
        BracketKind::PipeClip,
        BracketKind::GutterHanger,
    ] {
        v.push(on(
            &format!("bracket {kind:?}"),
            bracket(kind, 3),
            test_wall(),
        ));
    }
    for (i, e) in Emblem::ALL.into_iter().enumerate() {
        v.push(on(&format!("sign {e:?}"), sign(e, i as u32), test_wall()));
    }
    v.push(on("lantern wall", lantern(LanternKind::Wall), test_wall()));
    v.push(on("post lamp", lantern(LanternKind::Post), ground()));
    v.push(Subject::new("chain", chain(0.3)));
    for kind in [
        HardwareKind::Ring,
        HardwareKind::Latch,
        HardwareKind::Knocker,
    ] {
        v.push(on(
            &format!("hardware {kind:?}"),
            door_hardware(kind),
            door_leaf(),
        ));
    }
    v.push(on("grille", window_grille(0.7, 0.9, 5), test_wall()));
    v
}
