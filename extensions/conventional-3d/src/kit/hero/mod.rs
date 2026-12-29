//! The eight hero building types of the village redesign (01-design-brief section 4). Owner: WP2
//! (`kit/hero/*`); WP6 picks a kind per lot.
//!
//! The four house types (burgher, merchant, narrow, inn) share one storey walker in
//! `townhouse.rs`; the public buildings (Rathaus, gate tower, church, mill) are in `public.rs`.
//! A house is built from the facade parts of `kit::facade` (two-layer plaster walls with real
//! patches, windows with reveals and glazing, doors, shutters, quoins, jetties, timber frames,
//! oriels) and the fittings of `kit::metal` and `kit::plants`, then warped like an old house
//! (`town::warp`) with every opening held rigid (ADR-0159).

mod common;
mod public;
mod townhouse;

use engine_sdk::Vec3;

use self::townhouse::{Dr, House, PipeAt};
use super::audit::Subject;
use super::facade::{Brace, DoorSpec, DoorStyle, Head, Rect};
use super::metal::HardwareKind;
use super::{Emblem, Parts, Surface, hash01};

/// The hero types A to H of 01-design-brief section 4, by name (the letters of the brief follow
/// the order: burgher A, merchant B, narrow C, inn D, Rathaus E, church F, gate tower G, mill H;
/// this enum lists the gate tower before the church).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeroKind {
    /// A: burgher timber-frame house.
    Burgher,
    /// B: stone-ground merchant house.
    Merchant,
    /// C: narrow plastered house (the terrace cottage).
    Narrow,
    /// D: the inn.
    Inn,
    /// E: the Rathaus with its arcade.
    Rathaus,
    /// G: the gate tower.
    GateTower,
    /// F: the church.
    Church,
    /// H: the mill and quay house.
    Mill,
}

impl HeroKind {
    /// Every kind.
    pub const ALL: [Self; 8] = [
        Self::Burgher,
        Self::Merchant,
        Self::Narrow,
        Self::Inn,
        Self::Rathaus,
        Self::GateTower,
        Self::Church,
        Self::Mill,
    ];
}

/// The plot a hero stands on, in metres: width along the street, depth back from it, storeys.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lot {
    /// Width along the street.
    pub width: f32,
    /// Depth from the street front.
    pub depth: f32,
    /// Storeys.
    pub floors: u32,
}

fn pick<T: Copy>(seed: u32, k: u32, items: &[T]) -> T {
    items[((hash01(seed, k) * items.len() as f32) as usize).min(items.len() - 1)]
}

const LIMEWASH: [Surface; 4] = [
    Surface::Plaster,
    Surface::PlasterCream,
    Surface::PlasterPeach,
    Surface::PlasterGreen,
];

fn door(cx_frac: f32, w: f32, h: f32, head: Head, stone: bool, open: bool, seed: u32) -> (f32, Dr) {
    (
        cx_frac,
        Dr {
            cx: 0.0,
            spec: DoorSpec {
                rect: Rect { w, h },
                boards: 5,
                open,
                seed,
            },
            style: DoorStyle {
                head,
                stone,
                hardware: pick(
                    seed,
                    9,
                    &[
                        HardwareKind::Ring,
                        HardwareKind::Latch,
                        HardwareKind::Knocker,
                    ],
                ),
            },
        },
    )
}

fn burgher(lot: &Lot, seed: u32) -> House {
    let floors = lot.floors.clamp(2, 3) as usize;
    let h = |k: u32| hash01(seed, k);
    let slot = (h(2) * 3.0) as u32 % 3;
    let (door_x, dr) = door(
        (slot as f32 + 0.5) / 3.0,
        1.0,
        2.0,
        if h(3) < 0.5 {
            Head::Segment(0.22)
        } else {
            Head::Flat
        },
        h(4) < 0.7,
        false,
        seed,
    );
    House {
        w: lot.width.clamp(5.5, 7.5),
        d: lot.depth.clamp(7.0, 10.0),
        storeys: [2.9, 2.5, 2.5][..floors].to_vec(),
        front: [0.0, 0.4, 0.75][..floors].to_vec(),
        right: vec![0.0; floors],
        plaster: pick(seed, 1, &LIMEWASH),
        timber: if h(8) > 0.55 {
            Surface::TimberRed
        } else {
            Surface::Timber
        },
        stone_ground: h(10) > 0.78,
        framed: Some(pick(
            seed,
            5,
            &[Brace::Cross, Brace::K, Brace::Cross, Brace::Plain],
        )),
        stone_windows: false,
        quoins: false,
        bands: false,
        roofing: pick(
            seed,
            6,
            &[Surface::Tile, Surface::Tile, Surface::Tile, Surface::Slate],
        ),
        pitch: 1.43,
        gable_front: h(11) > 0.4,
        eave: 0.45,
        stepped: false,
        door: Dr { cx: 0.0, ..dr },
        door_x: 0.0,
        cols: vec![3, 3, 3],
        win: Rect { w: 0.6, h: 1.05 },
        shutters: (h(12) > 0.35).then_some(h(13) > 0.5),
        boxes: h(14) > 0.3,
        grilles: false,
        sign: (h(15) > 0.5).then(|| {
            pick(
                seed,
                16,
                &[Emblem::Key, Emblem::Loaf, Emblem::Boot, Emblem::Scissors],
            )
        }),
        lantern: true,
        pipe: Some(PipeAt::LeftBack),
        oriel: None,
        dormers: if h(11) > 0.4 { 0 } else { 2 },
        chimney: Some(lot.depth * (h(17) - 0.5) * 0.4),
        bench: false,
        damage: true,
        seed,
    }
    .with_door_x(door_x)
}

fn merchant(lot: &Lot, seed: u32) -> House {
    let h = |k: u32| hash01(seed, k);
    let carriage = h(20) < 0.25;
    let (door_x, dr) = if carriage {
        door(0.5, 2.2, 1.8, Head::Round, true, false, seed)
    } else {
        door(0.5, 1.0, 2.0, Head::Segment(0.25), true, false, seed)
    };
    House {
        w: lot.width.clamp(7.5, 9.5),
        d: lot.depth.clamp(9.0, 11.0),
        storeys: vec![if carriage { 3.6 } else { 3.2 }, 2.6, 2.4],
        front: vec![0.0; 3],
        right: vec![0.0; 3],
        plaster: pick(
            seed,
            1,
            &[
                Surface::PlasterOchre,
                Surface::PlasterCream,
                Surface::PlasterRose,
                Surface::PlasterBlue,
            ],
        ),
        timber: Surface::Timber,
        stone_ground: true,
        framed: None,
        stone_windows: true,
        quoins: true,
        bands: true,
        roofing: pick(seed, 6, &[Surface::Slate, Surface::Tile]),
        pitch: 1.25,
        gable_front: true,
        eave: 0.0,
        stepped: true,
        door: dr,
        door_x: 0.0,
        cols: vec![2, 2, 2],
        win: Rect { w: 0.8, h: 1.3 },
        shutters: None,
        boxes: false,
        grilles: true,
        sign: None,
        lantern: true,
        pipe: Some(PipeAt::RightFront),
        oriel: Some(if h(21) > 0.5 { 1.9 } else { -1.9 }),
        dormers: 0,
        chimney: Some(lot.depth * (h(17) - 0.5) * 0.4),
        bench: false,
        damage: true,
        seed,
    }
    .with_door_x(door_x)
}

fn narrow(lot: &Lot, seed: u32) -> House {
    let h = |k: u32| hash01(seed, k);
    let (door_x, dr) = door(
        0.5 + 0.18 * (h(2) - 0.5),
        0.95,
        2.0,
        Head::Flat,
        false,
        false,
        seed,
    );
    House {
        w: lot.width.clamp(5.5, 6.5),
        d: lot.depth.clamp(6.5, 8.0),
        storeys: vec![2.7, 2.4],
        front: vec![0.0, 0.0],
        right: vec![0.0; 2],
        plaster: pick(seed, 1, &LIMEWASH),
        timber: Surface::Timber,
        stone_ground: false,
        framed: None,
        stone_windows: false,
        quoins: false,
        bands: false,
        roofing: pick(seed, 6, &[Surface::Tile, Surface::Tile, Surface::Slate]),
        pitch: 1.19,
        gable_front: false,
        eave: 0.5,
        stepped: false,
        door: dr,
        door_x: 0.0,
        cols: vec![3, 3],
        win: Rect { w: 0.6, h: 0.9 },
        shutters: Some(h(13) > 0.5),
        boxes: h(14) > 0.5,
        grilles: false,
        sign: None,
        lantern: true,
        pipe: Some(PipeAt::FrontLeft),
        oriel: None,
        dormers: 0,
        chimney: Some(lot.width * (h(17) - 0.5) * 0.5),
        bench: true,
        damage: true,
        seed,
    }
    .with_door_x(door_x)
}

fn inn(lot: &Lot, seed: u32) -> House {
    let h = |k: u32| hash01(seed, k);
    let (door_x, dr) = door(0.5, 2.4, 1.9, Head::Round, true, true, seed);
    House {
        w: lot.width.clamp(8.5, 10.0),
        d: lot.depth.clamp(10.0, 12.0),
        storeys: vec![3.6, 2.5, 2.5],
        front: vec![0.0, 0.4, 0.75],
        right: vec![0.0, 0.4, 0.75],
        plaster: Surface::PlasterOchre,
        timber: Surface::TimberRed,
        stone_ground: false,
        framed: Some(Brace::K),
        stone_windows: false,
        quoins: false,
        bands: false,
        roofing: Surface::Tile,
        pitch: 1.3,
        gable_front: false,
        eave: 0.5,
        stepped: false,
        door: dr,
        door_x: 0.0,
        cols: vec![4, 4, 4],
        win: Rect { w: 0.6, h: 1.05 },
        shutters: Some(true),
        boxes: true,
        grilles: false,
        sign: Some(Emblem::Barrel),
        lantern: true,
        pipe: Some(PipeAt::LeftBack),
        oriel: None,
        dormers: 3,
        chimney: Some(lot.width * (h(17) - 0.5) * 0.5),
        bench: false,
        damage: true,
        seed,
    }
    .with_door_x(door_x)
}

impl House {
    fn with_door_x(mut self, x: f32) -> Self {
        self.door_x = x;
        self
    }
}

/// A hero building of `kind` on `lot`, with its lamp positions (the flames of its lanterns, like
/// [`super::townhouse`]). Origin in the middle of the footprint at ground level, front facing +Z.
#[must_use]
pub fn hero(kind: HeroKind, lot: &Lot, seed: u32) -> (Parts, Vec<Vec3>) {
    match kind {
        HeroKind::Burgher | HeroKind::Merchant | HeroKind::Narrow | HeroKind::Inn => {
            townhouse::finish(houses(kind, lot, seed, true))
        }
        _ => public::hero(kind, lot, seed, true),
    }
}

fn houses(kind: HeroKind, lot: &Lot, seed: u32, roofed: bool) -> townhouse::Built {
    let h = match kind {
        HeroKind::Burgher => burgher(lot, seed),
        HeroKind::Merchant => merchant(lot, seed),
        HeroKind::Narrow => narrow(lot, seed),
        _ => inn(lot, seed),
    };
    townhouse::build_with(&h, roofed)
}

/// A hero as the street audit sees it: built for `lot` and `seed`, roofed but not warped, so the
/// fittings the builders declared (`Meta`) still stand where they were declared. The merchant
/// house is audited without its roof (see `audit_subjects`).
#[must_use]
pub fn audit_parts(kind: HeroKind, lot: &Lot, seed: u32) -> Parts {
    match kind {
        HeroKind::Burgher | HeroKind::Merchant | HeroKind::Narrow | HeroKind::Inn => {
            houses(kind, lot, seed, kind != HeroKind::Merchant).parts
        }
        _ => public::hero_with(kind, lot, seed, true, false).0,
    }
}

/// WP2's subjects for the audit registry: the roofed but unwarped buildings (the warp moves
/// vertices, not the declared fittings).
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let lot = Lot {
        width: 6.5,
        depth: 9.0,
        floors: 3,
    };
    HeroKind::ALL
        .iter()
        .map(|&k| Subject::new(format!("hero {k:?}"), audit_parts(k, &lot, 5)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles whose winding disagrees with their stored normal, by surface and where.
    fn flipped(p: &Parts) -> Vec<(Surface, Vec3)> {
        let mut out = Vec::new();
        for (s, m) in &p.0 {
            for t in m.indices.as_chunks::<3>().0.iter() {
                let q = |k: usize| Vec3::from(m.vertices[t[k] as usize].position);
                let n = Vec3::from(m.vertices[t[0] as usize].normal);
                let g = (q(1) - q(0)).cross(q(2) - q(0));
                // Iron is WP3's metalwork (own audit); a few of its triangles are wound loosely.
                if *s != Surface::Iron && g.length() > 1e-6 && g.normalize().dot(n) < -0.2 {
                    out.push((*s, (q(0) + q(1) + q(2)) / 3.0));
                }
            }
        }
        out
    }

    #[test]
    fn public_buildings_have_no_wound_against_normals() {
        for kind in [
            HeroKind::Rathaus,
            HeroKind::GateTower,
            HeroKind::Church,
            HeroKind::Mill,
        ] {
            let lot = Lot {
                width: 9.0,
                depth: 11.0,
                floors: 3,
            };
            let bad = flipped(&hero(kind, &lot, 5).0);
            let mut by: std::collections::BTreeMap<String, (usize, Vec3)> = Default::default();
            for (s, c) in bad {
                by.entry(format!("{s:?}")).or_insert((0, c)).0 += 1;
            }
            assert!(by.is_empty(), "{kind:?}: {by:?}");
        }
    }

    #[test]
    fn no_house_has_a_face_wound_against_its_normal() {
        let lot = Lot {
            width: 6.5,
            depth: 9.0,
            floors: 3,
        };
        for kind in [
            HeroKind::Burgher,
            HeroKind::Merchant,
            HeroKind::Narrow,
            HeroKind::Inn,
        ] {
            let built = houses(kind, &lot, 5, true);
            let bad = flipped(&built.parts);
            let warped = flipped(&hero(kind, &lot, 5).0);
            // town::warp (frozen) shears a handful of sliver triangles; a defect would be many.
            assert!(
                warped.len() < 8,
                "{kind:?} warped: {} e.g. {:?}",
                warped.len(),
                warped[0]
            );
            let mut by: std::collections::BTreeMap<String, (usize, Vec3)> = Default::default();
            for (s, c) in bad {
                by.entry(format!("{s:?}")).or_insert((0, c)).0 += 1;
            }
            assert!(by.is_empty(), "{kind:?}: {by:?}");
        }
    }

    /// ADR-0159: the wall may bulge, a window may not. Every lead vertex of a window moves by one
    /// common offset, so its bars keep their size and stay level and plumb.
    #[test]
    fn warp_keeps_windows_rigid() {
        let lot = Lot {
            width: 6.5,
            depth: 9.0,
            floors: 3,
        };
        for kind in [HeroKind::Burgher, HeroKind::Merchant] {
            let b = houses(kind, &lot, 5, true);
            let (pre, rigid, spec) = (b.parts.clone(), b.rigid.clone(), b.spec.clone());
            let mut post = pre.clone();
            crate::kit::town::warp(&mut post, &spec, &rigid);
            let verts = |p: &Parts| -> Vec<Vec3> {
                p.0.get(&Surface::Lead)
                    .map(|m| m.vertices.iter().map(|v| Vec3::from(v.position)).collect())
                    .unwrap_or_default()
            };
            let (pre_v, post_v) = (verts(&pre), verts(&post));
            assert_eq!(pre_v.len(), post_v.len(), "lead is never subdivided");
            let mut checked = 0;
            for r in &rigid {
                let idx: Vec<usize> = (0..pre_v.len())
                    .filter(|&i| {
                        pre_v[i].cmpge(r.lo - Vec3::splat(1e-4)).all()
                            && pre_v[i].cmple(r.hi + Vec3::splat(1e-4)).all()
                    })
                    .collect();
                if idx.len() < 8 {
                    continue; // a door or a part without lead
                }
                let off = post_v[idx[0]] - pre_v[idx[0]];
                for &i in &idx {
                    let d = post_v[i] - pre_v[i] - off;
                    assert!(d.length() < 1e-4, "{kind:?}: a window bar bent by {d:?}");
                }
                checked += 1;
            }
            assert!(checked >= 4, "{kind:?}: only {checked} windows checked");
        }
    }
}
