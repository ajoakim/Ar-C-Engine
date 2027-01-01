//! Street structures and props (village redesign, WP5). Owner: WP5 (`kit/street/*`,
//! `kit/structures.rs`, `kit/props.rs`, `kit/clutter.rs`, `kit/terrain.rs`, `kit/buildings.rs`).
//!
//! Everything here is new geometry with proper joinery (see ADR-0171): the old builders in
//! `kit::{props, clutter, structures, town}` stay untouched until the world switches over (WP6).
//! Texture rule (R16): UVs are metres over the texture class tile on both axes, and on wood `u`
//! runs along the grain.

use std::f32::consts::{FRAC_PI_2, TAU};

use engine_sdk::{Quat, Vec3};

use super::audit::{Check, SizeBand, Subject};
use super::{Surface, hash01};

mod bridge;
mod checks;
mod dressing;
mod fountain;
mod kerb;
mod stairs;
mod stall;
mod tower;
mod util;
pub mod wood;

use super::{Parts, metal, plants};

pub use bridge::{arch, bridge};
pub use dressing::{MIN_APART, WALK_CLEAR, depth as prop_depth, dressing};
pub use fountain::fountain;
pub use kerb::{paving, plaza_paving, road_edge, road_edge_clear};
pub use stairs::{stairs, steps_for};
pub use stall::{cart, market_stall, sack};
pub use tower::{gate_tower, round_tower, town_wall, town_wall_at};
pub use util::panel_phase;
pub use wood::{barrel, bench, crate_box, firewood, hay_bale};

/// A street lamp for the square edge and the bridges: WP3's fluted post lamp (no bowling pins).
#[must_use]
pub fn lamp_post() -> Parts {
    metal::lantern(metal::LanternKind::Post)
}

/// What kind of prop a placement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropKind {
    /// A barrel.
    Barrel,
    /// A crate.
    Crate,
    /// A bench.
    Bench,
    /// A stack of firewood.
    Firewood,
    /// A potted shrub (`plants::shrub`).
    Shrub,
    /// A handcart.
    Cart,
}

/// One placed prop: ground position (x, z), yaw in radians and the seed of its builder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// What it is.
    pub kind: PropKind,
    /// Position on the ground plane (x, z) in street space.
    pub at: [f32; 2],
    /// Rotation about +Y.
    pub yaw: f32,
    /// Seed for its builder.
    pub seed: u32,
}

/// A street as the dressing sees it: the centreline, its width and the two frontage lines.
#[derive(Debug, Clone, PartialEq)]
pub struct StreetSpec {
    /// Centreline points (x, z), at least two.
    pub centreline: Vec<[f32; 2]>,
    /// Width between facades in metres.
    pub width: f32,
}

/// The geometry of a placed prop of `kind`, built from its `seed` (a handcart, bench, barrel, ...).
#[must_use]
pub fn prop(kind: PropKind, seed: u32) -> Parts {
    let h = |k: u32| hash01(seed, 7000 + k);
    // Arrangements: a crate often carries a smaller one turned a little, a barrel sometimes lies
    // on its side; every prop is 8 percent smaller to 12 percent larger than its neighbour.
    let built = match kind {
        PropKind::Barrel if h(1) < 0.15 => {
            let mut p = Parts::new();
            // Axis along the frontage (local x), resting on its bilge; the hoops and staves turn
            // with it, so the grain faces up as it was rolled.
            let rot = Quat::from_rotation_z(FRAC_PI_2) * Quat::from_rotation_y(h(2) * TAU);
            p.place(&barrel(seed), rot, Vec3::new(0.0, 0.335, 0.0));
            p
        }
        PropKind::Barrel => {
            let mut p = Parts::new();
            p.place(&barrel(seed), Quat::from_rotation_y(h(2) * TAU), Vec3::ZERO);
            p
        }
        PropKind::Crate if h(1) < 0.45 => {
            let mut p = crate_box(seed);
            let top = (p.bounds().1.y, 0.8 + 0.1 * h(3));
            let (dx, dz) = ((h(4) - 0.5) * 0.12, (h(5) - 0.5) * 0.12);
            let upper = crate_box(seed.wrapping_add(17)).scaled(top.1);
            p.place(
                &upper,
                Quat::from_rotation_y((h(6) - 0.5) * 0.9),
                Vec3::new(dx, top.0, dz),
            );
            p
        }
        PropKind::Crate => crate_box(seed),
        PropKind::Bench => bench(seed),
        PropKind::Firewood => firewood(seed),
        PropKind::Shrub => plants::shrub(seed, 0.28 + 0.1 * h(1)),
        PropKind::Cart => cart(seed),
    };
    // A shrub's size is its own (and scaling would move its leaf-atlas UVs out of their cells).
    let mut built = if kind == PropKind::Shrub {
        built
    } else {
        built.scaled(0.92 + 0.2 * h(8))
    };
    // One crate or bench in five was painted once (green or blue), the rest are bare oak.
    if matches!(kind, PropKind::Crate | PropKind::Bench)
        && h(9) < 0.2
        && let Some(m) = built.0.remove(&Surface::Plank)
    {
        let to = if h(10) < 0.5 {
            Surface::ShutterGreen
        } else {
            Surface::ShutterBlue
        };
        built.on(to).append_at(&m, Vec3::ZERO);
    }
    built
}

/// WP5's checks for the audit registry (stairs, watertight bridge).
#[must_use]
pub fn checks() -> Vec<Check> {
    checks::checks()
}

/// The name prefixes of the subjects `audit_subjects` registers (the test checks them).
pub const SUBJECT_NAMES: [&str; 17] = [
    "barrel",
    "crate",
    "firewood",
    "bench",
    "hay bale",
    "fountain",
    "bridge",
    "arch",
    "stairs",
    "stall",
    "cart",
    "sack",
    "tower",
    "gate",
    "wall",
    "road edge",
    "paving",
];

/// WP5's subjects for the audit registry.
#[must_use]
pub fn audit_subjects() -> Vec<Subject> {
    let mut v = Vec::new();
    for seed in [1, 2] {
        v.push(Subject {
            size: Some(SizeBand::BARREL),
            ..Subject::new(format!("barrel s{seed}"), barrel(seed))
        });
        v.push(Subject::new(format!("crate s{seed}"), crate_box(seed)));
        v.push(Subject::new(format!("firewood s{seed}"), firewood(seed)));
        v.push(Subject::new(format!("bench s{seed}"), bench(seed)));
        v.push(Subject::new(format!("hay bale s{seed}"), hay_bale(seed)));
        v.push(Subject::new(format!("cart s{seed}"), cart(seed)));
        v.push(Subject::new(format!("sack s{seed}"), sack(0.55, seed)));
    }
    for seed in [0, 1, 2] {
        v.push(Subject::new(
            format!("stall s{seed}"),
            market_stall(2.8, 1.8, seed),
        ));
    }
    v.push(Subject::new("bridge 3x6", bridge(3, 6.0, 6.0, 3.12)));
    v.push(Subject::new("bridge 1x8", bridge(1, 8.0, 4.0, 3.0)));
    v.push(Subject::new("arch 3.8", arch(3.8, 5.0)));
    for rise in [0.9, 1.5, 3.9] {
        v.push(Subject::new(format!("stairs {rise}"), stairs(rise, 1.6)));
    }
    v.push(Subject::new("fountain r2.0", fountain(2.0)));
    v.push(Subject::new("fountain r2.8", fountain(2.8)));
    v.push(Subject::new(
        "tower r2.6",
        round_tower(2.6, 9.0, 4.5, super::Surface::Ashlar, 3),
    ));
    v.push(Subject::new("gate 7x6", gate_tower(7.0, 6.0, 9.0, 3.2, 5)));
    v.push(Subject::new("wall 18", town_wall(18.0, 5.0, 4)));
    let curve: Vec<[f32; 2]> = (0..=12)
        .map(|i| {
            let t = i as f32 * 1.5;
            [t, 2.0 * (t * 0.25).sin()]
        })
        .collect();
    let rolling = |x: f32, z: f32| 0.03 * (x * 0.3).sin() + 0.02 * z;
    v.push(Subject::new(
        "road edge s-bend",
        road_edge(&curve, 2.0, 3, 0.04, &rolling),
    ));
    let plaza = [14.0, -6.0, 26.0, 6.0];
    let into = [[0.0, 1.0], [8.0, 0.5], [16.0, 0.0]];
    let mut join = Parts::new();
    join.on(super::Surface::Paving).append_at(
        &paving(&into, 3.0, 2.56, 0.04, &rolling, Some(plaza)),
        engine_sdk::Vec3::ZERO,
    );
    join.on(super::Surface::Paving).append_at(
        &plaza_paving(plaza, 1.5, 2.56, 0.04, &rolling),
        engine_sdk::Vec3::ZERO,
    );
    v.push(Subject::new("paving join", join));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builders_make_more_than_the_old_primitives() {
        assert!(barrel(1).triangles() > 500);
        assert!(bridge(3, 6.0, 4.0, 2.0).triangles() > 1000);
        assert!(stairs(1.5, 1.2).triangles() > 100);
        assert!(arch(3.0, 4.0).triangles() > 500);
        assert!(fountain(2.0).triangles() > 3000);
        assert!(crate_box(3).triangles() > 200 && firewood(1).triangles() > 500);
    }
}
