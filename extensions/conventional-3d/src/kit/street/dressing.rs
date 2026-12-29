//! Street dressing (R34): clusters of one to three props against the frontage, three to nine
//! metres between clusters, never on the walking line. No row, no equal spacing: the distances,
//! the sides, the kinds and the turns all come from the seed.

use std::f32::consts::PI;

use super::super::hash01;
use super::{Placed, PropKind, StreetSpec};

/// The least distance (m) between two placed props.
pub const MIN_APART: f32 = 0.55;

/// A point and the left-hand unit normal at arc length `s` of a polyline.
fn at(points: &[[f32; 2]], s: f32) -> ([f32; 2], [f32; 2]) {
    let mut left = s;
    for w in points.windows(2) {
        let (dx, dz) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let l = dx.hypot(dz);
        if l < 1e-6 {
            continue;
        }
        if left <= l {
            let t = left / l;
            return ([w[0][0] + dx * t, w[0][1] + dz * t], [dx / l, dz / l]);
        }
        left -= l;
    }
    let n = points.len();
    let (a, b) = (points[n - 2], points[n - 1]);
    let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-6);
    (b, [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
}

/// Clustered placement along `street` (see the module docs). Props sit 0.35 to 0.7 m from a
/// facade, parallel to it; a street of any width keeps its middle clear, and a cart or bench stands
/// alone. Deterministic for the seed.
#[must_use]
pub fn dressing(street: &StreetSpec, seed: u32) -> Vec<Placed> {
    let pts = &street.centreline;
    if pts.len() < 2 {
        return Vec::new();
    }
    let total: f32 = pts
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    let half = street.width * 0.5;
    let mut out: Vec<Placed> = Vec::new();
    let mut s = 1.5 + 3.0 * hash01(seed, 0);
    let mut cluster = 0u32;
    while s < total - 1.0 {
        let side: f32 = if hash01(seed, 100 + cluster) < 0.5 {
            -1.0
        } else {
            1.0
        };
        let r = hash01(seed, 200 + cluster);
        let count = if r < 0.5 {
            1
        } else if r < 0.85 {
            2
        } else {
            3
        };
        let mut reach = 0.0f32;
        for j in 0..count {
            let k = cluster * 8 + j;
            let along = s + reach;
            if along >= total - 0.5 {
                break;
            }
            let pick = hash01(seed, 300 + k);
            // Kinds by weight; a bench or a cart only stands alone.
            let kind = if count == 1 && pick < 0.12 {
                PropKind::Bench
            } else if count == 1 && pick < 0.2 {
                PropKind::Cart
            } else if pick < 0.45 {
                PropKind::Barrel
            } else if pick < 0.7 {
                PropKind::Crate
            } else if pick < 0.85 {
                PropKind::Firewood
            } else {
                PropKind::Shrub
            };
            let (p, d) = at(pts, along);
            let n = [-d[1], d[0]];
            let lateral = half - (0.4 + 0.3 * hash01(seed, 400 + k)) - depth(kind);
            // The prop's inner edge keeps a metre clear of the centreline (the walking line, 0.6 m
            // each side, and the lens of a walker): no room, no prop.
            if lateral - depth(kind) < WALK_CLEAR {
                reach += extent(kind) + 0.1;
                continue;
            }
            let spot = [p[0] + n[0] * lateral * side, p[1] + n[1] * lateral * side];
            let base = (-d[1]).atan2(d[0]);
            // Front towards the street: turn by half a turn on the +n side.
            let toward = if side > 0.0 { PI } else { 0.0 };
            let jitter = match kind {
                PropKind::Bench | PropKind::Cart | PropKind::Firewood => 0.0,
                PropKind::Crate => (hash01(seed, 500 + k) - 0.5) * 1.5,
                _ => (hash01(seed, 500 + k) - 0.5) * 0.8,
            };
            let placed = Placed {
                kind,
                at: spot,
                yaw: base + toward + jitter,
                seed: seed.wrapping_mul(31).wrapping_add(k),
            };
            let clear = out
                .iter()
                .all(|o| (o.at[0] - spot[0]).hypot(o.at[1] - spot[1]) >= MIN_APART);
            if clear {
                out.push(placed);
            }
            reach += extent(kind) + 0.1 + 0.4 * hash01(seed, 600 + k);
        }
        // Three to nine metres of bare frontage before the next cluster, from the last prop.
        s += reach + 3.0 + 6.0 * hash01(seed, 700 + cluster);
        cluster += 1;
    }
    out
}

/// How far from a street's centreline the inner edge of a prop stays (m).
pub const WALK_CLEAR: f32 = 1.0;

/// Rough footprint along the wall (m) of each kind.
#[must_use]
pub fn extent(kind: PropKind) -> f32 {
    match kind {
        PropKind::Barrel => 0.7,
        PropKind::Crate => 0.6,
        PropKind::Bench => 1.6,
        PropKind::Firewood => 1.2,
        PropKind::Shrub => 0.5,
        PropKind::Cart => 1.5,
    }
}

/// Half the footprint across the wall (m) of each kind, so its back touches the margin.
#[must_use]
pub fn depth(kind: PropKind) -> f32 {
    match kind {
        PropKind::Barrel => 0.34,
        PropKind::Crate => 0.3,
        PropKind::Bench => 0.17,
        PropKind::Firewood => 0.3,
        PropKind::Shrub => 0.25,
        PropKind::Cart => 0.5,
    }
}
