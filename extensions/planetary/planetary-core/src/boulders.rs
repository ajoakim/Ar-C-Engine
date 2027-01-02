//! Boulders and rocks on rocky airless worlds (ADR-0179): where they lie, as pure CPU data.
//!
//! Rocks sit on a world-fixed 3D lattice per tier, so they never move with the camera or the
//! drawn tiles. A lattice cell cut by the sphere of the nominal radius holds at most one rock,
//! which is then put on the terrain surface.

use engine_sdk::DVec3;
use engine_sdk::procedural::{splitmix64, unit_f64};

use crate::terrain::PlanetTerrain;

/// One rock size class.
#[derive(Clone, Copy, Debug)]
pub struct BoulderTier {
    /// Lattice cell edge in metres.
    pub cell_m: f64,
    /// Rocks exist up to this distance in metres from the point below the camera.
    pub range_m: f64,
    /// Rock radius range in metres (power law, many small and few large).
    pub radius_m: (f64, f64),
    /// Probability that a cell holds a rock.
    pub presence: f64,
}

/// Small rocks close by and boulders out to the near horizon.
pub const BOULDER_TIERS: [BoulderTier; 2] = [
    BoulderTier {
        cell_m: 4.0,
        range_m: 130.0,
        radius_m: (0.15, 1.2),
        presence: 0.35,
    },
    BoulderTier {
        cell_m: 30.0,
        range_m: 1500.0,
        radius_m: (1.2, 9.0),
        presence: 0.25,
    },
];

/// One placed rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boulder {
    /// Centre, planet-centred metres (partly sunk into the ground).
    pub position: DVec3,
    /// Unit normal of the ground it lies on (the app darkens rocks on ground facing away from
    /// the sun, which is in shadow).
    pub ground_normal: DVec3,
    /// Radius in metres.
    pub radius_m: f64,
    /// Random bits of the rock: shape variant and heading.
    pub bits: u64,
}

/// The rocks of `tier` seen from `altitude_m` above unit direction `centre`: those within the
/// tier's range of the eye. Rocks in the outer third of the range shrink to nothing, so they do
/// not pop in, sideways or on the way down.
#[must_use]
pub fn boulders_around(
    terrain: &PlanetTerrain,
    centre: DVec3,
    altitude_m: f64,
    tier: &BoulderTier,
) -> Vec<Boulder> {
    let radius = terrain.params().radius;
    let (c, range) = (tier.cell_m, tier.range_m);
    let alt = altitude_m.max(0.0);
    if alt >= range {
        return Vec::new();
    }
    // Reach along the ground.
    let reach = (range * range - alt * alt).sqrt();
    let p = centre * radius;
    let seed = splitmix64(terrain.crater_seed() ^ 0xB0_17_DE_55 ^ c.to_bits());
    let lo = [p.x, p.y, p.z].map(|v| ((v - reach) / c).floor() as i64);
    let hi = [p.x, p.y, p.z].map(|v| ((v + reach) / c).floor() as i64);
    let mut out = Vec::new();
    for ix in lo[0]..=hi[0] {
        for iy in lo[1]..=hi[1] {
            for iz in lo[2]..=hi[2] {
                let mid = DVec3::new(ix as f64 + 0.5, iy as f64 + 0.5, iz as f64 + 0.5) * c;
                // Only cells the sphere can cut (half diagonal 0.87 cells).
                if (mid.length() - radius).abs() > 0.87 * c {
                    continue;
                }
                let mut h = seed;
                for v in [ix, iy, iz] {
                    h = splitmix64(h.wrapping_add(v as u64));
                }
                let u = |k: u64| unit_f64(splitmix64(h ^ k));
                if u(1) >= tier.presence {
                    continue;
                }
                let q = mid + DVec3::new(u(2) - 0.5, u(3) - 0.5, u(4) - 0.5) * c;
                let len = q.length();
                if (len - radius).abs() > 0.5 * c {
                    continue;
                }
                let d = q / len;
                let ground = (d * radius - p).length();
                let dist = (ground * ground + alt * alt).sqrt();
                if dist >= range {
                    continue;
                }
                let fade = ((range - dist) / (range / 3.0)).min(1.0);
                let (r0, r1) = tier.radius_m;
                // Pareto (alpha 1) between r0 and r1 by inverse CDF.
                let size = r0 / (1.0 - u(5) * (1.0 - r0 / r1)) * fade;
                // Sunk by a third, which also hides the gap to the drawn (coarser) mesh.
                let height = terrain.sample(d).height - 0.3 * size;
                out.push(Boulder {
                    position: d * (radius + height),
                    ground_normal: ground_normal(terrain, d),
                    radius_m: size,
                    bits: splitmix64(h ^ 6),
                });
            }
        }
    }
    out
}

/// Step of the slope estimate, metres.
const SLOPE_STEP_M: f64 = 10.0;

fn ground_normal(terrain: &PlanetTerrain, d: DVec3) -> DVec3 {
    let radius = terrain.params().radius;
    let axis = if d.y.abs() < 0.9 { DVec3::Y } else { DVec3::X };
    let a = d.cross(axis).normalize();
    let b = d.cross(a);
    let point = |dir: DVec3| {
        let dir = dir.normalize();
        dir * (radius + terrain.sample(dir).height)
    };
    let step = SLOPE_STEP_M / radius;
    let at = point(d);
    (point(d + a * step) - at)
        .cross(point(d + b * step) - at)
        .normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::TerrainParams;

    #[test]
    fn rocks_stay_put_when_the_centre_moves() {
        let radius = 2.0e6;
        let t = PlanetTerrain::new(7, TerrainParams::rocky_airless(radius), 16).expect("terrain");
        let tier = &BOULDER_TIERS[0];
        let a_dir = DVec3::new(0.6, 0.48, 0.64);
        let b_dir = (a_dir + DVec3::new(0.0, 20.0 / radius, 0.0)).normalize();
        let a = boulders_around(&t, a_dir, 2.0, tier);
        let b = boulders_around(&t, b_dir, 2.0, tier);
        assert!(a.len() > 200, "{} rocks", a.len());
        assert_eq!(a, boulders_around(&t, a_dir, 2.0, tier));
        assert!(boulders_around(&t, a_dir, tier.range_m, tier).is_empty());
        // Well inside both ranges: the same rocks, bit for bit.
        let near = |v: &[Boulder]| -> Vec<Boulder> {
            v.iter()
                .filter(|r| (r.position.normalize() - a_dir).length() * radius < 60.0)
                .copied()
                .collect()
        };
        assert_eq!(near(&a), near(&b));
        assert!(
            a.iter()
                .all(|r| r.radius_m > 0.0 && r.radius_m <= tier.radius_m.1)
        );
        // Ground normals point out of the planet.
        assert!(
            a.iter()
                .all(|r| r.ground_normal.dot(r.position.normalize()) > 0.3)
        );
    }
}
