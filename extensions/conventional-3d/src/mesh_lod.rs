//! Mesh level of detail (Phase 84, ADR-0100): vertex-clustering simplification, a level chain, a
//! screen-size selection rule with hysteresis and per-frame splitting of instance batches by level.
//!
//! CPU and deterministic. A cell of a regular grid keeps the one original vertex nearest the cell's
//! centroid, so every kept vertex has an authored position, normal and uv (no averaging across
//! seams). The distance a vertex moves is at most the cell diagonal and is measured and stored as
//! the level's object-space `error`.

use std::collections::HashMap;

use engine_sdk::{
    DVec3, InstanceBatch, InstanceTransform, MAX_SHADOW_LODS, MaterialId, MeshHandle, ShadowLod,
    Vec3,
};

use crate::import::ImportedMesh;

/// One simplified mesh and what it cost.
#[derive(Debug, Clone, PartialEq)]
pub struct LodLevel {
    /// The geometry.
    pub mesh: ImportedMesh,
    /// Largest distance a vertex of the source moved to reach this level, in object units.
    pub error: f32,
    /// Triangle count.
    pub triangles: usize,
}

fn corners(m: &ImportedMesh) -> (Vec3, Vec3) {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in &m.vertices {
        lo = lo.min(Vec3::from(v.position));
        hi = hi.max(Vec3::from(v.position));
    }
    (lo, hi)
}

/// Cluster with an `n`-per-axis grid over the mesh bounds; `None` when the grid is empty.
fn cluster(m: &ImportedMesh, n: u32) -> LodLevel {
    let (lo, hi) = corners(m);
    let size = (hi - lo).max(Vec3::splat(1e-6));
    let cell = |p: [f32; 3]| -> (u32, u32, u32) {
        let t = (Vec3::from(p) - lo) / size * n as f32;
        (
            (t.x as u32).min(n - 1),
            (t.y as u32).min(n - 1),
            (t.z as u32).min(n - 1),
        )
    };
    let mut cells: HashMap<(u32, u32, u32), Vec<usize>> = HashMap::new();
    for (i, v) in m.vertices.iter().enumerate() {
        cells.entry(cell(v.position)).or_default().push(i);
    }
    // Keys in sorted order keep the output independent of hash order.
    let mut keys: Vec<_> = cells.keys().copied().collect();
    keys.sort_unstable();
    let mut rep_of = vec![u32::MAX; m.vertices.len()];
    let mut vertices = Vec::with_capacity(keys.len());
    let mut error = 0.0f32;
    for (new, key) in keys.iter().enumerate() {
        let members = &cells[key];
        let centroid = members
            .iter()
            .map(|&i| Vec3::from(m.vertices[i].position))
            .sum::<Vec3>()
            / members.len() as f32;
        let keep = *members
            .iter()
            .min_by(|&&a, &&b| {
                let da = Vec3::from(m.vertices[a].position).distance_squared(centroid);
                let db = Vec3::from(m.vertices[b].position).distance_squared(centroid);
                da.total_cmp(&db).then(a.cmp(&b))
            })
            .expect("a cell has members");
        let kept = Vec3::from(m.vertices[keep].position);
        for &i in members {
            rep_of[i] = new as u32;
            error = error.max(Vec3::from(m.vertices[i].position).distance(kept));
        }
        vertices.push(m.vertices[keep]);
    }
    let mut indices = Vec::with_capacity(m.indices.len());
    let mut seen = std::collections::HashSet::new();
    for t in m.indices.as_chunks::<3>().0 {
        let (a, b, c) = (
            rep_of[t[0] as usize],
            rep_of[t[1] as usize],
            rep_of[t[2] as usize],
        );
        if a == b || b == c || a == c {
            continue;
        }
        // The same triangle twice (same winding) adds nothing; the reverse winding is a back face
        // and stays.
        let key = [[a, b, c], [b, c, a], [c, a, b]]
            .into_iter()
            .min()
            .expect("three rotations");
        if seen.insert(key) {
            indices.extend_from_slice(&[a, b, c]);
        }
    }
    let triangles = indices.len() / 3;
    LodLevel {
        mesh: ImportedMesh {
            vertices,
            indices,
            material: m.material,
            tangents: None,
        },
        error,
        triangles,
    }
}

/// Simplify `mesh` to at most `ratio` of its triangles (`ratio` in `(0, 1]`): the finest grid whose
/// result fits. A ratio of 1 or a mesh that cannot shrink returns a copy with error 0.
///
/// # Panics
/// Never for a finite mesh; an empty mesh returns itself.
#[must_use]
pub fn simplify(mesh: &ImportedMesh, ratio: f32) -> LodLevel {
    let source = mesh.indices.len() / 3;
    let identity = || LodLevel {
        mesh: mesh.clone(),
        error: 0.0,
        triangles: source,
    };
    if source == 0 || ratio >= 1.0 || mesh.vertices.is_empty() {
        return identity();
    }
    let target = ((source as f32) * ratio.max(0.0)).floor() as usize;
    // Triangle count grows with the grid, not strictly; binary search the largest `n` that fits.
    let (mut lo, mut hi, mut best) = (1u32, 512u32, None);
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let level = cluster(mesh, mid);
        if level.triangles <= target {
            best = Some(level);
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    best.unwrap_or(LodLevel {
        mesh: ImportedMesh {
            vertices: Vec::new(),
            indices: Vec::new(),
            material: mesh.material,
            tangents: None,
        },
        error: (corners(mesh).1 - corners(mesh).0).length(),
        triangles: 0,
    })
}

/// The source plus one level per ratio (finest first); ratios must descend.
///
/// # Errors
/// A message when the ratios are not strictly descending values in `(0, 1)`.
pub fn build_chain(mesh: &ImportedMesh, ratios: &[f32]) -> Result<Vec<LodLevel>, &'static str> {
    if ratios.windows(2).any(|w| w[1] >= w[0]) || ratios.iter().any(|r| !(*r > 0.0 && *r < 1.0)) {
        return Err("ratios must descend inside (0, 1)");
    }
    let mut out = vec![simplify(mesh, 1.0)];
    out.extend(ratios.iter().map(|r| simplify(mesh, *r)));
    Ok(out)
}

/// How a level is chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodView {
    /// Pixels per metre at one metre distance: `viewport_height / (2 * tan(fov_y / 2))`.
    pub pixels_per_metre: f32,
    /// Largest acceptable projected error in pixels.
    pub threshold_px: f32,
    /// Hysteresis half-band as a fraction of the threshold, in `[0, 1)`.
    pub hysteresis: f32,
}

/// Projected error of a level at `distance` for an instance of `scale`.
#[must_use]
pub fn projected_error_px(error: f32, scale: f32, distance: f32, v: &LodView) -> f32 {
    error * scale * v.pixels_per_metre / distance.max(1e-3)
}

/// The level to draw: the coarsest whose projected error stays under the threshold, kept at
/// `prev` while `prev` lies inside the band the hysteresis opens around the threshold.
/// `errors` are the levels' errors, finest first (non-decreasing).
#[must_use]
pub fn select_level(
    errors: &[f32],
    scale: f32,
    distance: f32,
    prev: Option<usize>,
    v: &LodView,
) -> usize {
    let coarsest = |limit: f32| {
        errors
            .iter()
            .rposition(|e| projected_error_px(*e, scale, distance, v) <= limit)
            .unwrap_or(0)
    };
    let a = coarsest(v.threshold_px * (1.0 - v.hysteresis));
    let b = coarsest(v.threshold_px * (1.0 + v.hysteresis));
    match prev {
        Some(p) if (a..=b).contains(&p) => p,
        Some(p) if p < a => a,
        Some(_) => b,
        None => coarsest(v.threshold_px),
    }
}

/// One level of a [`LodBatch`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LodMeshLevel {
    /// The uploaded mesh of this level.
    pub mesh: MeshHandle,
    /// Bounding-sphere centre of the level.
    pub bound_center: Vec3,
    /// Bounding-sphere radius of the level.
    pub bound_radius: f32,
    /// Object-space error of the level.
    pub error: f32,
    /// Triangles of the level.
    pub triangles: usize,
}

/// Instances of one mesh in several levels (app state; the renderer sees plain batches).
#[derive(Debug, Clone, PartialEq)]
pub struct LodBatch {
    /// Levels, finest first.
    pub levels: Vec<LodMeshLevel>,
    /// Material shared by every level.
    pub material: MaterialId,
    /// The instances.
    pub items: Vec<InstanceTransform>,
    prev: Vec<u8>,
    /// The item indices of each level in bucket order, and each item's place in its bucket. An
    /// item that changes level leaves by swap-remove and joins the end of its new bucket, so the
    /// other items keep their places and the renderer rewrites a few slots, not the bucket's tail.
    members: Vec<Vec<u32>>,
    pos: Vec<u32>,
    /// The last selection with the cell of the camera, the view and the item count it was made for.
    cached: Option<(CacheKey, Vec<InstanceBatch>)>,
}

/// Side in metres of the cell the camera must leave before a batch selects its levels again
/// (v1.32): a quarter of a metre is far inside the hysteresis band of any level switch, and the
/// meadow's 25,000 tufts are then selected a few times a second, not every frame.
pub const SELECT_CELL_M: f64 = 0.25;

type CacheKey = ([i64; 3], [u32; 3], usize);

impl LodBatch {
    /// Create a batch. `levels` must be non-empty and at most 8 long.
    ///
    /// # Errors
    /// A message for an empty or too long chain.
    pub fn new(
        levels: Vec<LodMeshLevel>,
        material: MaterialId,
        items: Vec<InstanceTransform>,
    ) -> Result<Self, &'static str> {
        if levels.is_empty() || levels.len() > 8 {
            return Err("a lod batch needs 1 to 8 levels");
        }
        let prev = vec![u8::MAX; items.len()];
        Ok(Self {
            members: vec![Vec::new(); levels.len()],
            pos: vec![0; items.len()],
            levels,
            material,
            items,
            prev,
            cached: None,
        })
    }

    /// Split the instances by level for a camera at `camera` (in the instances' own frame) and
    /// return the plain batches to draw (levels with no instance are left out). The selection
    /// state is kept per instance, so the hysteresis holds from frame to frame. The selection is
    /// reused while the camera stays in one cell of `SELECT_CELL_M` with the same view and the
    /// same number of instances.
    pub fn select(&mut self, camera: DVec3, v: &LodView) -> Vec<InstanceBatch> {
        let key: CacheKey = (
            [camera.x, camera.y, camera.z].map(|c| (c / SELECT_CELL_M).floor() as i64),
            [
                v.pixels_per_metre.to_bits(),
                v.threshold_px.to_bits(),
                v.hysteresis.to_bits(),
            ],
            self.items.len(),
        );
        if let Some((k, out)) = &self.cached
            && *k == key
        {
            return out.clone();
        }
        let out = self.select_now(camera, v);
        self.cached = Some((key, out.clone()));
        out
    }

    fn select_now(&mut self, camera: DVec3, v: &LodView) -> Vec<InstanceBatch> {
        let errors: Vec<f32> = self.levels.iter().map(|l| l.error).collect();
        for (i, t) in self.items.iter().enumerate() {
            let d = (t.position.local() - camera).length() as f32;
            let prev = (self.prev[i] != u8::MAX).then_some(self.prev[i] as usize);
            let level = select_level(&errors, t.scale.max_element(), d, prev, v);
            if prev == Some(level) {
                continue;
            }
            if let Some(p) = prev {
                let m = &mut self.members[p];
                let at = self.pos[i] as usize;
                m.swap_remove(at);
                if let Some(&moved) = m.get(at) {
                    self.pos[moved as usize] = at as u32;
                }
            }
            self.prev[i] = level as u8;
            self.pos[i] = self.members[level].len() as u32;
            self.members[level].push(i as u32);
        }
        let buckets: Vec<Vec<InstanceTransform>> = self
            .members
            .iter()
            .map(|m| m.iter().map(|&i| self.items[i as usize]).collect())
            .collect();
        buckets
            .into_iter()
            .zip(&self.levels)
            .enumerate()
            .filter(|(_, (items, _))| !items.is_empty())
            .map(|(k, (items, l))| InstanceBatch {
                mesh: l.mesh,
                material: self.material,
                bound_center: l.bound_center,
                bound_radius: l.bound_radius,
                // The same instances as the last selection keep their `Arc`: the renderer then
                // converts and uploads nothing (ADR-0162).
                items: self
                    .cached
                    .iter()
                    .flat_map(|(_, old)| old)
                    .find(|o| o.mesh == l.mesh && *o.items == items[..])
                    .map_or_else(|| items.into(), |o| o.items.clone()),
                shadow_lods: self.shadow_lods(k),
            })
            .collect()
    }

    /// The coarser levels of level `k` as shadow proxies (ADR-0154): the coarsest of them, at most
    /// `MAX_SHADOW_LODS`. Both levels are measured against the source mesh, so the proxy may
    /// differ from level `k` by the sum of the two errors.
    fn shadow_lods(&self, k: usize) -> Vec<ShadowLod> {
        let coarser = &self.levels[k + 1..];
        let skip = coarser.len().saturating_sub(MAX_SHADOW_LODS);
        coarser[skip..]
            .iter()
            .map(|c| ShadowLod {
                mesh: c.mesh,
                error: c.error + self.levels[k].error,
            })
            .collect()
    }

    /// Triangles that `select`'s last result draws (all instances, culling aside).
    #[must_use]
    pub fn triangles_last(&self) -> usize {
        self.prev
            .iter()
            .filter(|p| **p != u8::MAX)
            .map(|p| self.levels[*p as usize].triangles)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foliage::{broadleaf, conifer};
    use crate::procedural::terrain_mesh;

    #[test]
    fn simplify_fits_the_ratio_keeps_bounds_and_is_deterministic() {
        let m = broadleaf(6.0, 10).mesh;
        let src = m.indices.len() / 3;
        let a = simplify(&m, 0.5);
        assert!(
            a.triangles <= src / 2 && a.triangles > src / 8,
            "{} of {src}",
            a.triangles
        );
        assert_eq!(a, simplify(&m, 0.5));
        let (lo, hi) = corners(&m);
        let (alo, ahi) = corners(&a.mesh);
        // Kept vertices are original vertices, so the bounds can only shrink.
        assert!(alo.cmpge(lo - 1e-6).all() && ahi.cmple(hi + 1e-6).all());
        assert!(
            a.mesh
                .indices
                .iter()
                .all(|&i| (i as usize) < a.mesh.vertices.len())
        );
        assert!(a.mesh.vertices.iter().all(|v| m.vertices.contains(v)));
        assert_eq!(simplify(&m, 1.0).mesh, m);
    }

    #[test]
    fn error_is_measured_and_grows_with_coarseness() {
        let m = terrain_mesh(10.0, 40, &|x, z| (x * 0.4).sin() + (z * 0.3).cos());
        let chain = build_chain(&m, &[0.5, 0.2, 0.05]).unwrap();
        assert_eq!(chain.len(), 4);
        assert_eq!(chain[0].error, 0.0);
        for w in chain.windows(2) {
            assert!(w[1].triangles < w[0].triangles);
            assert!(w[1].error >= w[0].error);
        }
        // The stated bound: no vertex moves farther than the grid's cell diagonal.
        let (lo, hi) = corners(&m);
        let diag = (hi - lo).length();
        assert!(chain[3].error <= diag);
        assert!(build_chain(&m, &[0.2, 0.5]).is_err());
    }

    #[test]
    fn winding_survives_a_flat_surface_stays_up() {
        let m = terrain_mesh(10.0, 30, &|_, _| 0.0);
        let level = simplify(&m, 0.2);
        assert!(level.triangles > 0);
        for t in level.mesh.indices.chunks(3) {
            let p: Vec<Vec3> = t
                .iter()
                .map(|&i| Vec3::from(level.mesh.vertices[i as usize].position))
                .collect();
            assert!(
                (p[1] - p[0]).cross(p[2] - p[0]).y > 0.0,
                "a triangle turned over"
            );
        }
    }

    #[test]
    fn a_tree_loses_most_triangles_and_keeps_its_height() {
        let m = conifer(9.0, 4).mesh;
        let l = simplify(&m, 0.3);
        let (_, hi) = corners(&l.mesh);
        assert!(l.triangles <= m.indices.len() / 3 * 3 / 10);
        assert!(hi.y > 6.0, "the crown survives: {}", hi.y);
    }

    fn view() -> LodView {
        LodView {
            pixels_per_metre: 1000.0,
            threshold_px: 2.0,
            hysteresis: 0.25,
        }
    }

    #[test]
    fn selection_goes_coarser_with_distance_and_holds_inside_the_band() {
        let errors = [0.0, 0.01, 0.05, 0.2];
        let v = view();
        assert_eq!(select_level(&errors, 1.0, 1.0, None, &v), 0);
        let far = select_level(&errors, 1.0, 400.0, None, &v);
        assert_eq!(far, 3);
        let mut last = 0;
        for d in [1.0, 5.0, 10.0, 30.0, 100.0, 300.0] {
            let l = select_level(&errors, 1.0, d, None, &v);
            assert!(l >= last);
            last = l;
        }
        // Hysteresis: oscillating +-10 percent around a switch distance changes nothing once a
        // level is chosen. Level 2 -> 3 switches where 0.2 * 1000 / d = 2, d = 100.
        let mut level = select_level(&errors, 1.0, 120.0, None, &v);
        assert_eq!(level, 3);
        let mut changes = 0;
        for k in 0..40 {
            let d = 100.0 * if k % 2 == 0 { 0.92 } else { 1.08 };
            let next = select_level(&errors, 1.0, d, Some(level), &v);
            changes += usize::from(next != level);
            level = next;
        }
        assert_eq!(changes, 0, "flicker");
        // Without the band the same walk flickers: the band is what holds it.
        let none = LodView {
            hysteresis: 0.0,
            ..v
        };
        let mut level = select_level(&errors, 1.0, 120.0, None, &none);
        let mut changes = 0;
        for k in 0..40 {
            let d = 100.0 * if k % 2 == 0 { 0.92 } else { 1.08 };
            let next = select_level(&errors, 1.0, d, Some(level), &none);
            changes += usize::from(next != level);
            level = next;
        }
        assert!(changes > 20, "control: {changes}");
        // A bigger instance needs a finer level at the same distance.
        assert!(
            select_level(&errors, 4.0, 100.0, None, &v)
                < select_level(&errors, 1.0, 100.0, None, &v)
        );
    }
}
