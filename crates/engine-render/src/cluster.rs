//! Clustered light assignment (Phase 26, ADR-0038): the grid, the cluster bounds and the CPU twin
//! of the `cluster-cull` compute kernel. No GPU API types.
//!
//! The view frustum is cut into `grid[0] x grid[1]` screen tiles (row 0 is the top) and `grid[2]`
//! exponential depth slices between `near` and `far` (the last slice is open ended). A cluster is
//! the view-space AABB of its frustum slice (x right, y up, z along the view axis). A light is its
//! bounding sphere: it is listed in every cluster whose AABB it touches. The lit shader finds the
//! cluster of a fragment from the camera-relative position with [`cluster_cell_of`] (the same
//! function), so the lists and the lookup agree by construction.

use glam::Vec3;

use crate::camera::Camera;
use crate::error::RenderError;
use crate::light::{ExtractedLight, LightKind};

/// Most lights one cluster lists (extra lights are counted in `overflow` and dropped).
pub const MAX_PER_CLUSTER: usize = 64;
/// Most clusters of one grid.
pub const MAX_CLUSTERS: usize = 16_384;
/// Far edge of the open-ended last slice.
const OPEN_FAR: f32 = 1.0e7;
/// The sphere radius is padded by this relative amount plus `PAD_ABS` so a fragment that lands in
/// a neighbouring cluster through rounding still sees the lights that matter.
const PAD_REL: f32 = 1.0e-3;
const PAD_ABS: f32 = 1.0e-2;

/// Clustered light culling settings (a generic scene setting, off by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterSettings {
    /// Cull point and spot lights per cluster on the GPU. Off: the shader loops over every light.
    pub enabled: bool,
    /// Tiles across, tiles down, depth slices.
    pub grid: [u32; 3],
    /// Distance of the last slice boundary; farther fragments share the last slice.
    pub max_distance: f32,
}

impl Default for ClusterSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            grid: [16, 9, 24],
            max_distance: 200.0,
        }
    }
}

impl ClusterSettings {
    /// Check the grid and distance.
    ///
    /// # Errors
    /// [`RenderError::InvalidLight`] naming the problem.
    pub fn validate(&self) -> Result<(), RenderError> {
        let [x, y, z] = self.grid;
        if x == 0 || y == 0 || z == 0 || (x * y * z) as usize > MAX_CLUSTERS || z > 64 {
            return Err(RenderError::InvalidLight("cluster grid out of range"));
        }
        if !(self.max_distance.is_finite() && self.max_distance > 0.0) {
            return Err(RenderError::InvalidLight(
                "cluster max_distance must be > 0",
            ));
        }
        Ok(())
    }

    /// Number of clusters.
    #[must_use]
    pub fn cell_count(&self) -> usize {
        (self.grid[0] * self.grid[1] * self.grid[2]) as usize
    }
}

/// The view the clusters are cut from, in camera-relative world axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterFrame {
    /// Settings the frame was built from.
    pub settings: ClusterSettings,
    /// Unit view axes.
    pub right: Vec3,
    /// Unit up.
    pub up: Vec3,
    /// Unit forward.
    pub forward: Vec3,
    /// Tangent of half the horizontal field of view.
    pub tan_x: f32,
    /// Tangent of half the vertical field of view.
    pub tan_y: f32,
    /// Depth of the first slice boundary.
    pub near: f32,
    /// Depth of the last slice boundary (before the open end).
    pub far: f32,
}

impl ClusterFrame {
    /// Frame of `camera` at `aspect` (width over height).
    ///
    /// # Errors
    /// Invalid settings.
    pub fn of(
        camera: &Camera,
        aspect: f32,
        settings: &ClusterSettings,
    ) -> Result<Self, RenderError> {
        settings.validate()?;
        let q = camera.orientation.normalize();
        let tan_y = (camera.fov_y_radians * 0.5).tan();
        let near = camera.z_near.max(1.0e-3);
        Ok(Self {
            settings: *settings,
            right: q * Vec3::X,
            up: q * Vec3::Y,
            forward: q * Vec3::NEG_Z,
            tan_x: tan_y * aspect,
            tan_y,
            near,
            far: settings.max_distance.max(near * 2.0),
        })
    }

    /// `ln(far / near)`, the slice scale.
    #[must_use]
    pub fn log_range(&self) -> f32 {
        (self.far / self.near).ln()
    }

    /// Depth of slice boundary `k` (0 is the near plane, `grid[2]` the last finite boundary).
    #[must_use]
    pub fn slice_depth(&self, k: u32) -> f32 {
        self.near * (self.far / self.near).powf(k as f32 / self.settings.grid[2] as f32)
    }
}

/// Depth slice of view depth `depth`: 0 at or before the near plane, the last slice beyond `far`.
#[must_use]
pub fn cluster_slice(frame: &ClusterFrame, depth: f32) -> u32 {
    let nz = frame.settings.grid[2];
    if depth <= frame.near {
        return 0;
    }
    let s = ((depth / frame.near).ln() / frame.log_range() * nz as f32).floor();
    (s.max(0.0) as u32).min(nz - 1)
}

/// Cluster index (`(z * gy + y) * gx + x`) of the camera-relative point `rel`, `None` when it is
/// at or behind the camera plane. Points outside the side planes clamp to the edge tile.
#[must_use]
pub fn cluster_cell_of(frame: &ClusterFrame, rel: Vec3) -> Option<usize> {
    let z = rel.dot(frame.forward);
    if z <= 0.0 {
        return None;
    }
    let [gx, gy, _] = frame.settings.grid;
    let u = rel.dot(frame.right) / (z * frame.tan_x) * 0.5 + 0.5;
    let v = 0.5 - rel.dot(frame.up) / (z * frame.tan_y) * 0.5;
    let tx = ((u * gx as f32).floor().max(0.0) as u32).min(gx - 1);
    let ty = ((v * gy as f32).floor().max(0.0) as u32).min(gy - 1);
    let tz = cluster_slice(frame, z);
    Some(((tz * gy + ty) * gx + tx) as usize)
}

/// View-space AABB `(min, max)` of cluster `cell` (x right, y up, z forward).
#[must_use]
pub fn cluster_bounds(frame: &ClusterFrame, cell: usize) -> (Vec3, Vec3) {
    let [gx, gy, gz] = frame.settings.grid;
    let c = cell as u32;
    let (ix, iy, iz) = (c % gx, (c / gx) % gy, c / (gx * gy));
    let z0 = if iz == 0 { 0.0 } else { frame.slice_depth(iz) };
    let z1 = if iz + 1 == gz {
        OPEN_FAR
    } else {
        frame.slice_depth(iz + 1)
    };
    let nx0 = -1.0 + 2.0 * ix as f32 / gx as f32;
    let nx1 = -1.0 + 2.0 * (ix + 1) as f32 / gx as f32;
    let ny1 = 1.0 - 2.0 * iy as f32 / gy as f32;
    let ny0 = 1.0 - 2.0 * (iy + 1) as f32 / gy as f32;
    let xs = [
        nx0 * frame.tan_x * z0,
        nx0 * frame.tan_x * z1,
        nx1 * frame.tan_x * z0,
        nx1 * frame.tan_x * z1,
    ];
    let ys = [
        ny0 * frame.tan_y * z0,
        ny0 * frame.tan_y * z1,
        ny1 * frame.tan_y * z0,
        ny1 * frame.tan_y * z1,
    ];
    let lo = |a: [f32; 4]| a.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = |a: [f32; 4]| a.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (Vec3::new(lo(xs), lo(ys), z0), Vec3::new(hi(xs), hi(ys), z1))
}

/// Does the sphere (`center` in view space, `radius`) touch the AABB? The padded radius is the
/// shader's test too.
#[must_use]
pub fn sphere_touches(center: Vec3, radius: f32, min: Vec3, max: Vec3) -> bool {
    let r = radius * (1.0 + PAD_REL) + PAD_ABS;
    let d = (min - center).max(Vec3::ZERO) + (center - max).max(Vec3::ZERO);
    d.dot(d) <= r * r
}

/// Per-cluster light lists: `counts[cell]` entries of `indices[cell * MAX_PER_CLUSTER ..]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterLists {
    /// Lights listed per cluster.
    pub counts: Vec<u32>,
    /// `MAX_PER_CLUSTER` slots per cluster, ascending light index, unused slots 0.
    pub indices: Vec<u32>,
    /// Number of (cluster, light) pairs dropped because a cluster was full.
    pub overflow: u32,
}

impl ClusterLists {
    /// The lights of `cell`.
    #[must_use]
    pub fn cell(&self, cell: usize) -> &[u32] {
        &self.indices[cell * MAX_PER_CLUSTER..cell * MAX_PER_CLUSTER + self.counts[cell] as usize]
    }
}

/// The CPU twin of the `cluster-cull` kernel: assign every point and spot light of `lights`
/// (indices refer to the slice; directional lights are skipped) to the clusters it touches.
#[must_use]
pub fn assign_lights(frame: &ClusterFrame, lights: &[ExtractedLight]) -> ClusterLists {
    let cells = frame.settings.cell_count();
    let mut out = ClusterLists {
        counts: vec![0; cells],
        indices: vec![0; cells * MAX_PER_CLUSTER],
        overflow: 0,
    };
    let spheres: Vec<(u32, Vec3, f32)> = lights
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind != LightKind::Directional)
        .map(|(i, l)| {
            let p = l.position;
            (
                i as u32,
                Vec3::new(p.dot(frame.right), p.dot(frame.up), p.dot(frame.forward)),
                l.range,
            )
        })
        .collect();
    for cell in 0..cells {
        let (min, max) = cluster_bounds(frame, cell);
        for &(i, c, r) in &spheres {
            if sphere_touches(c, r, min, max) {
                let n = out.counts[cell] as usize;
                if n < MAX_PER_CLUSTER {
                    out.indices[cell * MAX_PER_CLUSTER + n] = i;
                    out.counts[cell] += 1;
                } else {
                    out.overflow += 1;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_math::{FrameRegistry, WorldPos};

    fn frame(grid: [u32; 3], far: f32) -> ClusterFrame {
        let root = FrameRegistry::new().root();
        let mut cam = Camera::new(WorldPos::from_xyz(root, 0.0, 0.0, 0.0).unwrap());
        cam.orientation = glam::Quat::from_rotation_y(0.4) * glam::Quat::from_rotation_x(-0.2);
        ClusterFrame::of(
            &cam,
            16.0 / 9.0,
            &ClusterSettings {
                enabled: true,
                grid,
                max_distance: far,
            },
        )
        .unwrap()
    }

    /// Deterministic generator in [0, 1).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f32 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32) / 16_777_216.0
        }
    }

    fn point(p: Vec3, range: f32) -> ExtractedLight {
        ExtractedLight {
            kind: LightKind::Point,
            position: p,
            direction: Vec3::NEG_Y,
            color: [1.0; 3],
            range,
            cos_inner: 1.0,
            cos_outer: 1.0,
        }
    }

    #[test]
    fn slices_are_monotonic_and_cover_the_depth_range() {
        let f = frame([16, 9, 24], 200.0);
        assert!((f.slice_depth(0) - f.near).abs() < 1e-6);
        assert!((f.slice_depth(24) - 200.0).abs() < 1e-2);
        let mut last = 0;
        for i in 0..4000 {
            let d = 0.01 + i as f32 * 0.07;
            let s = cluster_slice(&f, d);
            assert!(s >= last && s < 24);
            last = s;
        }
        assert_eq!(cluster_slice(&f, 0.0), 0);
        assert_eq!(cluster_slice(&f, 1.0e6), 23);
    }

    #[test]
    fn every_point_lies_in_the_aabb_of_its_cell() {
        let f = frame([16, 9, 24], 200.0);
        let mut g = Lcg(7);
        for _ in 0..4000 {
            let z = 0.2 + g.next() * 400.0;
            let x = (g.next() * 2.0 - 1.0) * z * f.tan_x;
            let y = (g.next() * 2.0 - 1.0) * z * f.tan_y;
            let rel = f.right * x + f.up * y + f.forward * z;
            let cell = cluster_cell_of(&f, rel).unwrap();
            let (lo, hi) = cluster_bounds(&f, cell);
            let e = 1.0e-3 * z + 1.0e-3;
            assert!(
                x >= lo.x - e
                    && x <= hi.x + e
                    && y >= lo.y - e
                    && y <= hi.y + e
                    && z >= lo.z - e
                    && z <= hi.z + e,
                "point {x} {y} {z} cell {cell} bounds {lo:?} {hi:?}"
            );
        }
        assert!(cluster_cell_of(&f, -f.forward).is_none());
    }

    #[test]
    fn a_light_is_listed_in_the_cell_of_every_point_it_reaches() {
        let f = frame([16, 9, 24], 200.0);
        let mut g = Lcg(11);
        let lights: Vec<ExtractedLight> = (0..200)
            .map(|_| {
                let z = 0.5 + g.next() * 150.0;
                let p = f.right * ((g.next() * 2.0 - 1.0) * z * f.tan_x)
                    + f.up * ((g.next() * 2.0 - 1.0) * z * f.tan_y)
                    + f.forward * z;
                point(p, 0.5 + g.next() * 12.0)
            })
            .collect();
        let lists = assign_lights(&f, &lights);
        assert_eq!(lists.overflow, 0);
        for _ in 0..2000 {
            let z = 0.3 + g.next() * 200.0;
            let rel = f.right * ((g.next() * 2.0 - 1.0) * z * f.tan_x)
                + f.up * ((g.next() * 2.0 - 1.0) * z * f.tan_y)
                + f.forward * z;
            let cell = cluster_cell_of(&f, rel).unwrap();
            for (i, l) in lights.iter().enumerate() {
                if (l.position - rel).length() < l.range * 0.999 {
                    assert!(
                        lists.cell(cell).contains(&(i as u32)),
                        "light {i} missing in cell {cell}"
                    );
                }
            }
        }
        // Ascending order inside every list.
        for c in 0..f.settings.cell_count() {
            assert!(lists.cell(c).windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn full_clusters_count_their_overflow_and_directional_lights_are_skipped() {
        let f = frame([4, 4, 4], 50.0);
        let mut lights: Vec<ExtractedLight> =
            (0..100).map(|_| point(f.forward * 3.0, 1.0)).collect();
        lights.push(ExtractedLight {
            kind: LightKind::Directional,
            ..point(Vec3::ZERO, 1.0)
        });
        let lists = assign_lights(&f, &lights);
        let busiest = lists.counts.iter().copied().max().unwrap();
        assert_eq!(busiest as usize, MAX_PER_CLUSTER);
        assert!(lists.overflow >= 36);
        assert!(lists.indices.iter().all(|&i| i < 100));
    }

    #[test]
    fn validation_rejects_bad_grids() {
        let ok = ClusterSettings::default();
        assert!(ok.validate().is_ok());
        for bad in [
            ClusterSettings {
                grid: [0, 9, 24],
                ..ok
            },
            ClusterSettings {
                grid: [200, 200, 8],
                ..ok
            },
            ClusterSettings {
                max_distance: f32::NAN,
                ..ok
            },
            ClusterSettings {
                max_distance: 0.0,
                ..ok
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }
}
