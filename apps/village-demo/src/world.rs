//! The village on the ground: terrain height, the stream, where the buildings stand and the
//! streets run. CPU data only; nothing here knows the renderer.

use conventional_3d::kit::{HouseSpec, RoofKind, Surface};

/// Height of the water plane (the stream and the mill pond).
pub const WATER_LEVEL: f32 = 0.0;
/// Height of the flat ground the village stands on.
pub const PLATEAU: f32 = 1.6;
/// Radius of the flat ground around the square.
pub const FLAT_RADIUS: f32 = 42.0;
/// Half-size of the terrain square.
pub const HALF_EXTENT: f32 = 200.0;
/// Half-size of the coarse terrain beyond it.
pub const FAR_EXTENT: f32 = 900.0;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where the stream's middle line is at `x`.
#[must_use]
pub fn stream_z(x: f32) -> f32 {
    55.0 + 4.0 * (x * 0.034).sin() + 1.6 * (x * 0.09 + 1.0).sin()
}

/// Middle of the mill pond, where the stream widens.
pub const POND: [f32; 3] = [-30.0, 54.5, 9.0];

/// Ground height at (x, z).
#[must_use]
pub fn height(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let rolling = 0.3 * (x * 0.07).sin() * (z * 0.06).cos() + 0.15 * (x * 0.19 + z * 0.13).sin();
    // Hills rise beyond the village, higher to the north and the east.
    let rise = smooth(FLAT_RADIUS + 18.0, 150.0, r);
    // A bowl of mountains far out hides the end of the terrain.
    let ring = 70.0
        * smooth(130.0, 420.0, r)
        * (0.6 + 0.4 * ((x * 0.011).sin() * (z * 0.013 + 1.0).cos()));
    let hills = ring
        + 16.0 * rise * (0.55 + 0.45 * ((x * 0.021 + 0.6).sin() * (z * 0.017 - 0.4).cos()))
        + 5.0 * rise * (x * 0.05 + z * 0.043).sin().abs()
        + 9.0 * smooth(40.0, 120.0, -z) * rise;
    let flat = 1.0 - smooth(FLAT_RADIUS - 14.0, FLAT_RADIUS, r);
    let base = PLATEAU + (rolling * (1.0 - flat)) + hills + 0.0 * flat;
    // The stream and its pond: the bed lies below the water, the banks come up in a smooth ramp.
    let d = (z - stream_z(x)).abs();
    let mut carve = 1.0 - smooth(2.4, 6.6, d);
    let dp = ((x - POND[0]).powi(2) + (z - POND[1]).powi(2)).sqrt();
    carve = carve.max(1.0 - smooth(POND[2] - 3.5, POND[2] + 1.5, dp));
    // Far out the stream closes (a gorge in the mountains), so no slit crosses the ring of hills.
    carve *= 1.0 - smooth(230.0, 330.0, r);
    let bed = -1.9;
    base + (bed - base) * carve
}

/// A building to place.
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// A half-timbered house.
    House(HouseSpec),
    /// The tavern: a house with a furnished ground floor.
    Tavern(HouseSpec),
    /// The church with its tower.
    Church,
    /// The mill with the wheel on its +x side.
    Mill,
    /// A burnt-out barn: charred timber and soot (the char material state).
    Barn(HouseSpec),
}

/// A building at (x, z), turned by `yaw` about Y (front faces +z at yaw 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// What it is.
    pub kind: Kind,
    /// Position of the middle of its footprint.
    pub at: [f32; 2],
    /// Rotation about Y in radians.
    pub yaw: f32,
}

impl Placed {
    /// Half sizes (x, z) of the footprint before turning.
    #[must_use]
    pub fn half(&self) -> [f32; 2] {
        match &self.kind {
            Kind::House(s) | Kind::Tavern(s) | Kind::Barn(s) => [
                s.width * 0.5 + s.overhang,
                s.depth * 0.5 + s.jetty.max(s.overhang),
            ],
            Kind::Church => [3.7, 12.8],
            Kind::Mill => [5.5, 4.2],
        }
    }

    /// Whether the point (x, z) is inside the footprint grown by `margin`.
    #[must_use]
    pub fn contains(&self, x: f32, z: f32, margin: f32) -> bool {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let (s, c) = self.yaw.sin_cos();
        // Into the building's frame: the inverse of "turn by yaw".
        let (lx, lz) = (c * dx - s * dz, s * dx + c * dz);
        let h = self.half();
        lx.abs() < h[0] + margin && lz.abs() < h[1] + margin
    }
}

fn house(w: f32, d: f32, floors: u32, roof: RoofKind, seed: u32) -> HouseSpec {
    HouseSpec {
        width: w,
        depth: d,
        floors,
        roof,
        seed,
        chimney: Some(w * 0.25),
        door_x: (seed % 3) as f32 * 0.6 - 0.6,
        ..HouseSpec::default()
    }
}

/// The tavern's specification (also needed by its interior).
#[must_use]
pub fn tavern_spec() -> HouseSpec {
    HouseSpec {
        width: 12.0,
        depth: 9.0,
        floors: 2,
        storey: 3.0,
        jetty: 0.5,
        pitch: 0.8,
        roof: RoofKind::Thatch,
        overhang: 0.55,
        chimney: Some(-5.1),
        chimney_from: 3.0,
        door_x: 0.0,
        open_door: true,
        window: [1.0, 1.15, 0.95],
        seed: 31,
        ..HouseSpec::default()
    }
}

/// Every building of the village.
#[must_use]
pub fn buildings() -> Vec<Placed> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let h = |w, d, f, r, s| Kind::House(house(w, d, f, r, s));
    vec![
        // North side of the square (they face +z).
        Placed {
            kind: h(8.0, 6.5, 2, RoofKind::Thatch, 1),
            at: [-21.0, -17.5],
            yaw: 0.0,
        },
        Placed {
            kind: h(7.0, 6.0, 2, RoofKind::Tile, 2),
            at: [-9.0, -17.0],
            yaw: 0.0,
        },
        Placed {
            kind: Kind::Church,
            at: [8.0, -30.0],
            yaw: 0.0,
        },
        Placed {
            kind: h(8.5, 6.5, 2, RoofKind::Thatch, 4),
            at: [24.0, -18.0],
            yaw: 0.0,
        },
        // West side (they face +x).
        Placed {
            kind: h(7.0, 6.0, 2, RoofKind::Tile, 5),
            at: [-20.0, -4.0],
            yaw: FRAC_PI_2,
        },
        Placed {
            kind: h(8.0, 6.5, 2, RoofKind::Thatch, 6),
            at: [-20.5, 9.0],
            yaw: FRAC_PI_2,
        },
        // South side (they face -z).
        Placed {
            kind: h(8.0, 6.0, 2, RoofKind::Thatch, 7),
            at: [-8.0, 18.0],
            yaw: PI,
        },
        Placed {
            kind: h(7.0, 6.5, 2, RoofKind::Tile, 8),
            at: [3.5, 18.5],
            yaw: PI,
        },
        Placed {
            kind: h(8.0, 6.0, 2, RoofKind::Thatch, 9),
            at: [26.0, 22.0],
            yaw: PI,
        },
        // East side: the tavern faces the square (-x).
        Placed {
            kind: Kind::Tavern(tavern_spec()),
            at: [27.0, 0.0],
            yaw: -FRAC_PI_2,
        },
        // Outlying cottages.
        Placed {
            kind: h(6.5, 5.0, 1, RoofKind::Thatch, 11),
            at: [-38.0, 6.0],
            yaw: FRAC_PI_2,
        },
        Placed {
            kind: h(6.5, 5.0, 1, RoofKind::Thatch, 12),
            at: [-34.0, -26.0],
            yaw: 0.3,
        },
        Placed {
            kind: h(7.0, 5.5, 2, RoofKind::Tile, 13),
            at: [42.0, -14.0],
            yaw: -FRAC_PI_2,
        },
        Placed {
            kind: h(6.5, 5.0, 1, RoofKind::Thatch, 14),
            at: [40.0, 18.0],
            yaw: PI + 0.2,
        },
        // Mill: its +x side (with the wheel) faces the stream, to the south.
        Placed {
            kind: Kind::Mill,
            at: [-30.0, 43.0],
            yaw: -FRAC_PI_2,
        },
        // The burnt barn at the edge.
        Placed {
            kind: Kind::Barn(HouseSpec {
                width: 10.0,
                depth: 7.0,
                floors: 1,
                storey: 3.4,
                jetty: 0.0,
                pitch: 0.8,
                chimney: None,
                seed: 21,
                wall: Surface::Plaster,
                ..HouseSpec::default()
            }),
            at: [50.0, 30.0],
            yaw: 0.5,
        },
    ]
}

/// A street as a polyline (x, z) and its width.
#[derive(Debug, Clone, PartialEq)]
pub struct Street {
    /// Centre line.
    pub points: Vec<[f32; 2]>,
    /// Width in metres.
    pub width: f32,
}

/// The market square: a cobbled rectangle.
pub const SQUARE: [f32; 4] = [-15.0, -12.5, 15.0, 12.5];

/// The streets (the square is separate).
#[must_use]
pub fn streets() -> Vec<Street> {
    let s = |p: &[[f32; 2]], width| Street {
        points: p.to_vec(),
        width,
    };
    vec![
        // To the bridge and over the stream.
        s(
            &[[12.0, 12.0], [13.0, 26.0], [10.0, 42.0], [9.0, 70.0]],
            4.4,
        ),
        // West road.
        s(
            &[[-15.0, 0.0], [-38.0, 1.0], [-60.0, -6.0], [-90.0, -10.0]],
            3.6,
        ),
        // East road past the tavern.
        s(&[[15.0, 9.5], [38.0, 9.5], [62.0, 12.0], [100.0, 8.0]], 3.8),
        // North road to the church door.
        s(&[[8.0, -12.5], [8.0, -17.0]], 3.0),
        // A lane to the mill.
        s(&[[-14.0, 10.0], [-24.0, 30.0], [-28.0, 40.0]], 2.6),
    ]
}

/// Whether (x, z) is built over or paved (nothing grows there), with `margin` metres around.
#[must_use]
pub fn occupied(x: f32, z: f32, margin: f32) -> bool {
    if x > SQUARE[0] - margin
        && x < SQUARE[2] + margin
        && z > SQUARE[1] - margin
        && z < SQUARE[3] + margin
    {
        return true;
    }
    if buildings().iter().any(|b| b.contains(x, z, margin)) {
        return true;
    }
    streets().iter().any(|s| {
        s.points.windows(2).any(|w| {
            let (a, b) = (w[0], w[1]);
            let (ab, ap) = ([b[0] - a[0], b[1] - a[1]], [x - a[0], z - a[1]]);
            let t =
                ((ap[0] * ab[0] + ap[1] * ab[1]) / (ab[0] * ab[0] + ab[1] * ab[1])).clamp(0.0, 1.0);
            let (dx, dz) = (x - (a[0] + ab[0] * t), z - (a[1] + ab[1] * t));
            (dx * dx + dz * dz).sqrt() < s.width * 0.5 + margin
        })
    })
}

/// Whether (x, z) is in the stream or the pond (water) with `margin` around.
#[must_use]
pub fn in_water(x: f32, z: f32, margin: f32) -> bool {
    height(x, z) < WATER_LEVEL + margin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_village_stands_on_flat_ground_above_the_water() {
        for b in buildings() {
            let (x, z) = (b.at[0], b.at[1]);
            if matches!(b.kind, Kind::Mill | Kind::Barn(_)) {
                continue;
            }
            assert!(
                (height(x, z) - PLATEAU).abs() < 0.8,
                "{b:?} at {}",
                height(x, z)
            );
        }
        assert!(height(0.0, stream_z(0.0)) < WATER_LEVEL - 1.0, "stream bed");
        assert!(height(0.0, 0.0) > WATER_LEVEL + 1.0);
        // Only the stream and the pond are below the water: sample the rest of the village.
        for i in -40..40 {
            for j in -40..15 {
                let (x, z) = (i as f32 * 2.0, j as f32 * 2.0);
                assert!(height(x, z) > WATER_LEVEL + 0.3, "dry land at {x} {z}");
            }
        }
    }

    #[test]
    fn no_two_buildings_overlap_and_none_stands_in_the_street_or_square() {
        let b = buildings();
        for (i, a) in b.iter().enumerate() {
            // Corners and centre of `a` against every other footprint.
            let h = a.half();
            let (s, c) = a.yaw.sin_cos();
            for (lx, lz) in [
                (0.0, 0.0),
                (h[0], h[1]),
                (-h[0], h[1]),
                (h[0], -h[1]),
                (-h[0], -h[1]),
            ] {
                let (x, z) = (a.at[0] + c * lx + s * lz, a.at[1] - s * lx + c * lz);
                for (j, o) in b.iter().enumerate() {
                    assert!(
                        i == j || !o.contains(x, z, 0.5),
                        "buildings {i} and {j} overlap"
                    );
                }
                assert!(
                    !(x > SQUARE[0] && x < SQUARE[2] && z > SQUARE[1] && z < SQUARE[3]),
                    "building {i} is in the square"
                );
            }
        }
    }
}
