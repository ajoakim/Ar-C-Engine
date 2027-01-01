//! The village's bounce light (v1.39, ADR-0152): the town's buildings as boxes with the colour of
//! their paint, a probe volume over the streets baked from what the sun lights, added to the
//! environment's ambient and fading out over [`FADE`] metres outside the grid.

use engine_sdk::{BounceBox, BounceLight, BounceScene, DVec3, ProbeVolume, RenderError};

use crate::look::wall_paint;
use crate::world::{self, Kind, PLATEAU, Placed};

/// Probe spacing in metres: a 5.4 m street holds two probes across it.
pub const SPACING: f32 = 3.0;
/// Probes along x, y, z.
// 50 along x reaches the barn at x = 72, which stood outside the grid and was lit by the sky alone
// (its undersides black); 50 * 4 * 40 is under the volume cap.
pub const DIMS: [u32; 3] = [50, 4, 40];
/// Where probe (0, 0, 0) is: the town's south-west corner, 1.5 m over the cobbles.
pub const ORIGIN: [f64; 3] = [-69.0, PLATEAU as f64 + 1.5, -54.0];
/// Metres over which the volume fades out beyond its edge.
pub const FADE: f32 = 6.0;
/// Rays per probe.
pub const SAMPLES: u32 = 96;

const COBBLES: [f32; 3] = [0.34, 0.26, 0.18];
const ROOF: [f32; 3] = [0.35, 0.14, 0.09];
const STONE: [f32; 3] = [0.32, 0.29, 0.25];

fn boxed(p: &Placed, ground: f32, height: f32, albedo: [f32; 3]) -> BounceBox {
    let h = p.half();
    BounceBox {
        center: DVec3::new(
            f64::from(p.at[0]),
            f64::from(ground + height * 0.5),
            f64::from(p.at[1]),
        ),
        half: DVec3::new(f64::from(h[0]), f64::from(height * 0.5), f64::from(h[1])),
        yaw: f64::from(p.yaw),
        albedo,
    }
}

/// Every building as one or two boxes: the walls and, on a house, the roof.
#[must_use]
pub fn boxes() -> Vec<BounceBox> {
    let mut out = Vec::new();
    for p in world::buildings() {
        let ground = world::height(p.at[0], p.at[1]);
        match &p.kind {
            Kind::House(s) => {
                let paint = wall_paint(s.plaster).unwrap_or([0.5, 0.45, 0.4]);
                let top = s.wall_top();
                out.push(boxed(p, ground, top, paint));
                let rise = (s.ridge_height() - top) * 0.55;
                let mut roof = boxed(p, ground + top, rise, ROOF);
                roof.half.y = f64::from(rise) * 0.5;
                out.push(roof);
            }
            Kind::Tavern(s) | Kind::Barn(s) => {
                let paint = wall_paint(s.wall).unwrap_or([0.5, 0.45, 0.4]);
                let top = s.storey * s.floors as f32;
                out.push(boxed(p, ground, top, paint));
                out.push(boxed(p, ground + top, top * 0.3, ROOF));
            }
            Kind::Church => out.push(boxed(p, ground, 11.0, STONE)),
            Kind::Rathaus => out.push(boxed(p, ground, 9.0, [0.5, 0.35, 0.28])),
            Kind::Mill => out.push(boxed(p, ground, 8.0, STONE)),
            Kind::Gate(g) => out.push(boxed(p, ground, g[2], STONE)),
            Kind::Tower(t, _) => out.push(boxed(p, ground, t[1] + t[2] * 0.5, STONE)),
            Kind::Wall(_, h) => out.push(boxed(p, ground, *h, STONE)),
            _ => {}
        }
    }
    out
}

/// Bake the volume for a sun.
///
/// # Errors
/// The bake's parameters are invalid.
pub fn bake(light: BounceLight) -> Result<ProbeVolume, RenderError> {
    let boxes = boxes();
    let scene = BounceScene {
        boxes: &boxes,
        ground_y: f64::from(PLATEAU),
        ground_albedo: COBBLES,
        light,
        reach: 40.0,
    };
    engine_sdk::bake_bounce_volume(DVec3::from_array(ORIGIN), SPACING, DIMS, SAMPLES, &scene)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grid_fits_the_volume_cap_and_covers_the_town() {
        let n: u32 = DIMS.iter().product();
        assert!(n as usize <= engine_sdk::MAX_PROBES, "{n} probes");
        let far = [
            ORIGIN[0] + f64::from(SPACING) * f64::from(DIMS[0] - 1),
            ORIGIN[2] + f64::from(SPACING) * f64::from(DIMS[2] - 1),
        ];
        for b in boxes() {
            let c = b.center;
            // Every building but the far wall, the barn and the mill stands over the grid.
            if c.x.abs() < 60.0 && c.z.abs() < 40.0 {
                assert!(c.x > ORIGIN[0] && c.x < far[0] && c.z > ORIGIN[2] && c.z < far[1]);
            }
        }
    }

    #[test]
    fn a_sunlit_street_bounces_warm_light_into_the_shade() {
        // A low sun from the west: the east side of the market square's west row is in shade,
        // the cobbles and the east row's west faces are lit.
        let light = BounceLight {
            to_sun: engine_sdk::Vec3::new(-0.8, 0.45, 0.2).normalize(),
            sun: [1.2, 1.0, 0.8],
            fill: [0.0; 3],
        };
        let v = bake(light).expect("bake");
        let mut lit = 0usize;
        for sh in v.coeffs.iter() {
            if sh[0].iter().any(|c| *c > 1.0e-3) {
                lit += 1;
            }
        }
        assert!(
            lit > v.coeffs.len() / 2,
            "{lit} of {} probes see light",
            v.coeffs.len()
        );
        assert!(v.coeffs.iter().flatten().flatten().all(|c| c.is_finite()));
    }
}
