//! Helpers that lay out many copies of one mesh as an [`InstanceBatch`] (Phase 24).

use engine_sdk::{
    DVec3, FrameId, InstanceBatch, InstanceTransform, MaterialId, MathError, MeshHandle, Quat,
    Vec3, WorldPos, bounding_sphere,
};

use crate::import::ImportedMesh;

/// `count` transforms on a square grid in the XZ plane centred on `center`, `spacing` metres
/// apart, each with its own yaw and a scale between 0.6 and 1 (deterministic).
///
/// # Errors
/// Fails when a position is not finite.
pub fn grid_transforms(
    frame: FrameId,
    center: DVec3,
    count: usize,
    spacing: f64,
) -> Result<Vec<InstanceTransform>, MathError> {
    let side = (count as f64).sqrt().ceil().max(1.0) as usize;
    let half = side as f64 * spacing * 0.5;
    (0..count)
        .map(|i| {
            let (x, z) = ((i % side) as f64, (i / side) as f64);
            let position = WorldPos::new(
                frame,
                center + DVec3::new(x * spacing - half, 0.0, -(z * spacing)),
            )?;
            Ok(InstanceTransform {
                position,
                rotation: Quat::from_rotation_y(i as f32 * 0.37),
                scale: Vec3::splat(0.6 + 0.4 * ((i * 7 % 5) as f32 / 4.0)),
            })
        })
        .collect()
}

/// A batch of `count` grid-placed copies of `mesh` (whose CPU-side geometry is `source`, used for
/// the bounding sphere).
///
/// # Errors
/// Fails when a position is not finite.
pub fn grid_batch(
    mesh: MeshHandle,
    material: MaterialId,
    source: &ImportedMesh,
    frame: FrameId,
    center: DVec3,
    count: usize,
    spacing: f64,
) -> Result<InstanceBatch, MathError> {
    let (bound_center, bound_radius) = bounding_sphere(source.vertices.iter().map(|v| v.position));
    Ok(InstanceBatch {
        mesh,
        material,
        bound_center,
        bound_radius,
        items: grid_transforms(frame, center, count, spacing)?.into(),
        shadow_lods: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_has_count_distinct_positions_around_the_centre() {
        let frames = engine_sdk::FrameRegistry::new();
        let t = grid_transforms(frames.root(), DVec3::new(1.0e6, 0.0, 0.0), 10, 3.0).unwrap();
        assert_eq!(t.len(), 10);
        let mut seen: Vec<_> = t
            .iter()
            .map(|x| x.position.local().to_array().map(|v| v as i64))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 10);
        assert!(t.iter().all(|x| x.scale.x >= 0.6 && x.scale.x <= 1.0));
    }
}
