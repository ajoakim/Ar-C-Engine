//! Deterministic instance scatter (Phase 83, ADR-0099): trees, grass and rice laid over a rectangle.
//!
//! Candidates come from a jittered grid. Each candidate stays inside its cell shrunk by half the
//! minimum spacing on every side, so two kept points are never closer than `min_spacing` (the
//! guarantee is by construction, no pair search). The hash of `(seed, cell, stream)` replaces a
//! random generator, so a layout depends on nothing but its settings.

use engine_sdk::{
    DVec3, FrameId, InstanceBatch, InstanceTransform, MaterialId, MathError, MeshHandle, Quat,
    Vec3, WorldPos, bounding_sphere,
};

use crate::import::ImportedMesh;

/// Why a scatter was refused.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ScatterError {
    /// A setting is out of range.
    #[error("invalid scatter setting: {0}")]
    Invalid(&'static str),
    /// The layout would hold more instances than `max_count`.
    #[error("scatter would place {count} instances (max {max})")]
    TooMany {
        /// Instances the layout holds.
        count: usize,
        /// The cap in the settings.
        max: usize,
    },
    /// A position was not finite.
    #[error(transparent)]
    Math(#[from] MathError),
}

/// Rectangle in the XZ plane, in metres from the scatter origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterRegion {
    /// Smallest (x, z).
    pub min: [f64; 2],
    /// Largest (x, z).
    pub max: [f64; 2],
}

/// How to scatter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterSettings {
    /// Layout seed.
    pub seed: u64,
    /// Edge of one grid cell in metres; must exceed `min_spacing`.
    pub cell: f64,
    /// Smallest distance between two kept points in metres (XZ), at least 0.
    pub min_spacing: f64,
    /// Fraction of cells that get an instance, in `[0, 1]`.
    pub density: f32,
    /// Uniform scale range `[lo, hi]`.
    pub scale: [f32; 2],
    /// Largest lean from vertical in radians (grass and rice lean, trees barely).
    pub tilt_max: f32,
    /// Steepest ground slope that takes an instance, in radians.
    pub max_slope: f32,
    /// Lowest and highest ground height that take an instance.
    pub height_range: [f64; 2],
    /// Cap; a layout above it is refused, never silently cut.
    pub max_count: usize,
}

impl Default for ScatterSettings {
    fn default() -> Self {
        Self {
            seed: 1,
            cell: 4.0,
            min_spacing: 2.0,
            density: 1.0,
            scale: [0.8, 1.2],
            tilt_max: 0.05,
            max_slope: 0.7,
            height_range: [f64::MIN, f64::MAX],
            max_count: 1_000_000,
        }
    }
}

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A value in `[0, 1)` for `(seed, ix, iz, stream)`; the top 53 bits of a splitmix64 chain.
fn unit(seed: u64, ix: i64, iz: i64, stream: u64) -> f64 {
    let h =
        mix(mix(mix(seed ^ stream.wrapping_mul(0xD6E8_FEB8_6659_FD93)) ^ ix as u64) ^ iz as u64);
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn validate(region: &ScatterRegion, s: &ScatterSettings) -> Result<(), ScatterError> {
    let finite = region.min.iter().chain(&region.max).all(|v| v.is_finite());
    if !finite || region.max[0] <= region.min[0] || region.max[1] <= region.min[1] {
        return Err(ScatterError::Invalid("region"));
    }
    if !(s.cell.is_finite() && s.cell > 0.0) {
        return Err(ScatterError::Invalid("cell"));
    }
    if !(s.min_spacing.is_finite() && s.min_spacing >= 0.0 && s.min_spacing < s.cell) {
        return Err(ScatterError::Invalid("min_spacing must be in [0, cell)"));
    }
    if !(0.0..=1.0).contains(&s.density) {
        return Err(ScatterError::Invalid("density"));
    }
    if !(s.scale[0].is_finite() && s.scale[0] > 0.0 && s.scale[1] >= s.scale[0]) {
        return Err(ScatterError::Invalid("scale"));
    }
    if !(s.tilt_max.is_finite() && s.tilt_max >= 0.0 && s.max_slope.is_finite()) {
        return Err(ScatterError::Invalid("tilt or slope"));
    }
    Ok(())
}

/// Slope of `ground` at (x, z) in radians, from central differences over `eps` metres.
fn slope(ground: &dyn Fn(f64, f64) -> Option<f64>, x: f64, z: f64, eps: f64) -> Option<f32> {
    let dx = ground(x + eps, z)? - ground(x - eps, z)?;
    let dz = ground(x, z + eps)? - ground(x, z - eps)?;
    Some(((dx * dx + dz * dz).sqrt() / (2.0 * eps)).atan() as f32)
}

/// Scatter transforms over `region`, offset by `origin` in `frame`.
///
/// `ground(x, z)` is the ground height at a point or `None` where nothing may stand (water, a
/// road, outside a map); it is where masks live. Points whose slope or height fall outside the
/// settings are dropped, then `density` thins the rest.
///
/// # Errors
/// `Invalid` for a setting out of range, `TooMany` above `max_count`, `Math` for a non-finite
/// position.
pub fn scatter_transforms(
    frame: FrameId,
    origin: DVec3,
    region: &ScatterRegion,
    s: &ScatterSettings,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Result<Vec<InstanceTransform>, ScatterError> {
    validate(region, s)?;
    let c = s.cell;
    let (ix0, ix1) = (
        (region.min[0] / c).floor() as i64,
        (region.max[0] / c).ceil() as i64,
    );
    let (iz0, iz1) = (
        (region.min[1] / c).floor() as i64,
        (region.max[1] / c).ceil() as i64,
    );
    let pad = s.min_spacing * 0.5;
    let span = c - s.min_spacing;
    let mut out = Vec::new();
    for iz in iz0..iz1 {
        for ix in ix0..ix1 {
            if unit(s.seed, ix, iz, 0) >= f64::from(s.density) {
                continue;
            }
            let x = ix as f64 * c + pad + unit(s.seed, ix, iz, 1) * span;
            let z = iz as f64 * c + pad + unit(s.seed, ix, iz, 2) * span;
            if x < region.min[0] || x >= region.max[0] || z < region.min[1] || z >= region.max[1] {
                continue;
            }
            let Some(y) = ground(x, z) else { continue };
            if y < s.height_range[0] || y > s.height_range[1] {
                continue;
            }
            match slope(ground, x, z, 0.25) {
                Some(a) if a <= s.max_slope => {}
                _ => continue,
            }
            if out.len() >= s.max_count {
                return Err(ScatterError::TooMany {
                    count: out.len() + 1,
                    max: s.max_count,
                });
            }
            let yaw = (unit(s.seed, ix, iz, 3) * std::f64::consts::TAU) as f32;
            let lean = (unit(s.seed, ix, iz, 4) as f32) * s.tilt_max;
            let lean_dir = (unit(s.seed, ix, iz, 5) * std::f64::consts::TAU) as f32;
            let tilt = Quat::from_axis_angle(Vec3::new(lean_dir.cos(), 0.0, lean_dir.sin()), lean);
            let k = s.scale[0] + (unit(s.seed, ix, iz, 6) as f32) * (s.scale[1] - s.scale[0]);
            out.push(InstanceTransform {
                position: WorldPos::new(frame, origin + DVec3::new(x, y, z))?,
                rotation: tilt * Quat::from_rotation_y(yaw),
                scale: Vec3::splat(k),
            });
        }
    }
    Ok(out)
}

/// A batch of scattered copies of `mesh` (whose CPU geometry is `source`, for the bounds).
///
/// # Errors
/// As [`scatter_transforms`].
#[allow(clippy::too_many_arguments)]
pub fn scatter_batch(
    mesh: MeshHandle,
    material: MaterialId,
    source: &ImportedMesh,
    frame: FrameId,
    origin: DVec3,
    region: &ScatterRegion,
    settings: &ScatterSettings,
    ground: &dyn Fn(f64, f64) -> Option<f64>,
) -> Result<InstanceBatch, ScatterError> {
    let (bound_center, bound_radius) = bounding_sphere(source.vertices.iter().map(|v| v.position));
    Ok(InstanceBatch {
        mesh,
        material,
        bound_center,
        bound_radius,
        items: scatter_transforms(frame, origin, region, settings, ground)?.into(),
        shadow_lods: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region() -> ScatterRegion {
        ScatterRegion {
            min: [-50.0, -50.0],
            max: [50.0, 50.0],
        }
    }

    fn flat(_: f64, _: f64) -> Option<f64> {
        Some(0.0)
    }

    fn xz(t: &InstanceTransform) -> (f64, f64) {
        let p = t.position.local();
        (p.x, p.z)
    }

    fn run(s: &ScatterSettings, g: &dyn Fn(f64, f64) -> Option<f64>) -> Vec<InstanceTransform> {
        let frames = engine_sdk::FrameRegistry::new();
        scatter_transforms(frames.root(), DVec3::ZERO, &region(), s, g).unwrap()
    }

    #[test]
    fn same_seed_same_bits_other_seed_other_layout() {
        let s = ScatterSettings::default();
        let (a, b) = (run(&s, &flat), run(&s, &flat));
        assert_eq!(a, b);
        let c = run(&ScatterSettings { seed: 2, ..s }, &flat);
        assert_ne!(a, c);
    }

    #[test]
    fn no_pair_is_closer_than_the_minimum_spacing() {
        let s = ScatterSettings {
            cell: 3.0,
            min_spacing: 2.5,
            ..ScatterSettings::default()
        };
        let t = run(&s, &flat);
        assert!(t.len() > 500);
        for i in 0..t.len() {
            for j in i + 1..t.len() {
                let (a, b) = (xz(&t[i]), xz(&t[j]));
                let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                assert!(d >= s.min_spacing - 1e-9, "pair {i} {j} at {d}");
            }
        }
    }

    #[test]
    fn density_thins_and_masks_remove() {
        let full = run(&ScatterSettings::default(), &flat).len();
        let half = run(
            &ScatterSettings {
                density: 0.5,
                ..ScatterSettings::default()
            },
            &flat,
        )
        .len();
        assert!(
            half > full * 4 / 10 && half < full * 6 / 10,
            "{half} of {full}"
        );
        // A pond: nothing stands inside radius 20.
        let pond = |x: f64, z: f64| ((x * x + z * z).sqrt() > 20.0).then_some(0.0);
        let t = run(&ScatterSettings::default(), &pond);
        assert!(t.len() < full);
        assert!(t.iter().all(|i| {
            let (x, z) = xz(i);
            (x * x + z * z).sqrt() > 20.0
        }));
    }

    #[test]
    fn slope_and_height_masks_apply() {
        // A ramp rising 1 m per metre in x (45 degrees = 0.785 rad).
        let ramp = |x: f64, _: f64| Some(x);
        let s = ScatterSettings {
            max_slope: 0.5,
            ..ScatterSettings::default()
        };
        assert!(run(&s, &ramp).is_empty(), "too steep everywhere");
        let s = ScatterSettings {
            max_slope: 1.0,
            height_range: [0.0, 10.0],
            ..ScatterSettings::default()
        };
        let t = run(&s, &ramp);
        assert!(!t.is_empty());
        assert!(
            t.iter()
                .all(|i| (0.0..=10.0).contains(&i.position.local().y))
        );
    }

    #[test]
    fn scale_tilt_and_cap_hold() {
        let s = ScatterSettings {
            scale: [0.5, 0.75],
            tilt_max: 0.2,
            ..ScatterSettings::default()
        };
        for i in run(&s, &flat) {
            assert!((0.5..=0.75).contains(&i.scale.x));
            let up = i.rotation * Vec3::Y;
            assert!(up.dot(Vec3::Y).clamp(-1.0, 1.0).acos() <= 0.2 + 1e-4);
        }
        let frames = engine_sdk::FrameRegistry::new();
        let capped = ScatterSettings {
            max_count: 10,
            ..ScatterSettings::default()
        };
        let e = scatter_transforms(frames.root(), DVec3::ZERO, &region(), &capped, &flat);
        assert!(matches!(e, Err(ScatterError::TooMany { max: 10, .. })));
        let bad = ScatterSettings {
            min_spacing: 9.0,
            ..ScatterSettings::default()
        };
        let e = scatter_transforms(frames.root(), DVec3::ZERO, &region(), &bad, &flat);
        assert!(matches!(e, Err(ScatterError::Invalid(_))));
    }
}
