//! GLB meshes in the material lab (Phase 48, ADR-0063).
//!
//! A lab slot can hold a glTF model instead of the analytic sphere. [`load_model`] imports the file
//! with the bounded importer, bakes the node transforms into one triangle soup, centres it and
//! scales it so its bounding sphere is the unit sphere (so the sheet camera frames it like a
//! sphere), fills in tangents when the file has none, and maps the first glTF material onto the
//! lab material model. Both lab renderers ray-cast the triangles directly.
//!
//! The CPU renderer finds the closest triangle through a [`Bvh`] built once per mesh (ADR-0069);
//! the GPU pass still tests every triangle, hence [`MAX_MESH_TRIANGLES`].
//!
//! Limits (shortcuts): one material per slot (the first primitive's), no emissive map, alpha or
//! glTF extensions.

use std::path::Path;

use engine_sdk::{AssetError, AssetId, Vec3};

use crate::error::ImportError;
use crate::import::{ImportedModel, ImportedTexture, check_uri, import_gltf_path};
use crate::lab::LabError;
use crate::lab_bvh::{Bvh, tri_hit};
use crate::material_file::{MaterialData, MaterialFile, Relief};

/// Most triangles in a lab mesh (the GPU pass tests every triangle for every ray; the CPU BVH would
/// allow more).
pub const MAX_MESH_TRIANGLES: usize = 20_000;

/// One mesh vertex, in the normalised frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabVertex {
    /// Position.
    pub p: [f32; 3],
    /// Unit normal.
    pub n: [f32; 3],
    /// Texture coordinate (glTF convention: origin top left, `v` down).
    pub uv: [f32; 2],
    /// Tangent `xyz` and handedness `w` (bitangent = `n x t * w`, towards decreasing `v`).
    pub t: [f32; 4],
}

/// Triangle soup fitted to the unit bounding sphere.
#[derive(Debug, Clone, PartialEq)]
pub struct LabMesh {
    /// Triangles; counter-clockwise front faces, but both sides are shaded.
    pub tris: Vec<[LabVertex; 3]>,
    bvh: Bvh,
}

impl LabMesh {
    /// A mesh of `tris` with its BVH built.
    pub fn new(tris: Vec<[LabVertex; 3]>) -> Self {
        let bvh = Bvh::build(&tris);
        Self { tris, bvh }
    }

    /// Closest hit `(triangle, bu, bv)` of the ray `o + s * dir` (`s > 1e-4`) through the BVH; the
    /// same triangle and barycentrics as [`Self::closest_brute`].
    pub fn closest(&self, o: Vec3, dir: Vec3) -> Option<(usize, f32, f32)> {
        self.bvh.closest(&self.tris, o, dir)
    }

    /// Test every triangle in order (the reference for the BVH, and the loop of the GPU pass).
    pub fn closest_brute(&self, o: Vec3, dir: Vec3) -> Option<(usize, f32, f32)> {
        let mut best = (f32::MAX, usize::MAX);
        let mut hit = None;
        for (i, tri) in self.tris.iter().enumerate() {
            if let Some((s, bu, bv)) = tri_hit(tri, o, dir)
                && s < best.0
            {
                best = (s, i);
                hit = Some((i, bu, bv));
            }
        }
        hit
    }

    /// Bytes held by the BVH.
    pub fn bvh_bytes(&self) -> usize {
        self.bvh.bytes()
    }
}

/// A loaded slot model: the mesh and the material of its first primitive, when it has one.
#[derive(Debug, Clone)]
pub struct LabModel {
    /// Geometry.
    pub mesh: LabMesh,
    /// glTF material mapped onto the lab model; `None` when the file has no material.
    pub material: Option<MaterialData>,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> Vec3 {
    Vec3::from(a) - Vec3::from(b)
}

/// Asset id of a model file in `assets/models` (IMP-04). Scene files (ADR-0058) list assets by
/// `AssetId::as_uuid()`; the key is the path below `assets/`, so a scene and a sheet that name the
/// same file agree. Keys are normalised (slashes, lower case), hence the lower-case naming rule in
/// `assets/README.md`.
///
/// # Errors
/// None in practice (the `models/` prefix keeps the key non-empty); the type is `from_key`'s.
pub fn model_asset_id(file: &str) -> Result<AssetId, AssetError> {
    AssetId::from_key(&format!("models/{file}"))
}

/// Asset id of a material folder entry `assets/materials/<name>` (see [`model_asset_id`]).
///
/// # Errors
/// None in practice, as for [`model_asset_id`].
pub fn material_asset_id(name: &str) -> Result<AssetId, AssetError> {
    AssetId::from_key(&format!("materials/{name}"))
}

/// Per-vertex tangents from positions, normals and texture coordinates, in the glTF convention
/// (`w` is the handedness so that `n x t * w` points towards decreasing `v`, the +Y of a normal
/// map). Vertices on degenerate triangles get any tangent perpendicular to the normal.
pub fn compute_tangents(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
) -> Vec<[f32; 4]> {
    let n = positions.len();
    let (mut tan, mut bit) = (vec![Vec3::ZERO; n], vec![Vec3::ZERO; n]);
    for tri in indices.as_chunks::<3>().0 {
        let [i0, i1, i2] = tri.map(|i| i as usize);
        let (e1, e2) = (
            sub(positions[i1], positions[i0]),
            sub(positions[i2], positions[i0]),
        );
        let (du1, dv1) = (uvs[i1][0] - uvs[i0][0], uvs[i1][1] - uvs[i0][1]);
        let (du2, dv2) = (uvs[i2][0] - uvs[i0][0], uvs[i2][1] - uvs[i0][1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-20 {
            continue;
        }
        let t = (e1 * dv2 - e2 * dv1) / det;
        // Direction of decreasing v.
        let b = -(e2 * du1 - e1 * du2) / det;
        for i in [i0, i1, i2] {
            tan[i] += t;
            bit[i] += b;
        }
    }
    (0..n)
        .map(|i| {
            let nn = Vec3::from(normals[i]);
            let t = tan[i] - nn * nn.dot(tan[i]);
            let t = if t.length() > 1e-12 && t.is_finite() {
                t.normalize()
            } else {
                // Any perpendicular: cross with the axis the normal is least aligned with.
                let axis = if nn.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
                nn.cross(axis).normalize_or(Vec3::X)
            };
            let w = if nn.cross(t).dot(bit[i]) < 0.0 {
                -1.0
            } else {
                1.0
            };
            [t.x, t.y, t.z, w]
        })
        .collect()
}

/// Build the normalised mesh of a model.
///
/// # Errors
/// [`LabError::BadModel`] when it has no triangles or more than [`MAX_MESH_TRIANGLES`].
pub fn mesh_from_model(model: &ImportedModel, file: &str) -> Result<LabMesh, LabError> {
    let bad = |reason| LabError::BadModel {
        file: file.to_owned(),
        reason,
    };
    // Mesh instances with the node chain applied; a file without a scene uses every mesh as is.
    let mut instances: Vec<(usize, Option<usize>)> = Vec::new();
    for (ni, node) in model.nodes.iter().enumerate() {
        instances.extend(node.meshes.iter().map(|m| (*m, Some(ni))));
    }
    if instances.is_empty() {
        instances.extend((0..model.meshes.len()).map(|m| (m, None)));
    }
    let apply = |mut node: Option<usize>, p: Vec3, normal: bool| {
        let mut v = p;
        while let Some(i) = node {
            let t = &model.nodes[i].local;
            v = if normal {
                t.rotation * (v / t.scale)
            } else {
                t.rotation * (v * t.scale) + t.translation.as_vec3()
            };
            node = model.nodes[i].parent;
        }
        v
    };
    let mut tris: Vec<[LabVertex; 3]> = Vec::new();
    for (mi, node) in instances {
        let m = &model.meshes[mi];
        let positions: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.position).collect();
        let normals: Vec<[f32; 3]> = m.vertices.iter().map(|v| v.normal).collect();
        let uvs: Vec<[f32; 2]> = m.vertices.iter().map(|v| v.uv).collect();
        let tangents = match &m.tangents {
            Some(t) => t.clone(),
            None => compute_tangents(&positions, &normals, &uvs, &m.indices),
        };
        let vertex = |i: u32| {
            let i = i as usize;
            let p = apply(node, Vec3::from(positions[i]), false);
            let n = apply(node, Vec3::from(normals[i]), true).normalize_or(Vec3::Y);
            let t = apply(
                node,
                Vec3::new(tangents[i][0], tangents[i][1], tangents[i][2]),
                true,
            )
            .normalize_or(Vec3::X);
            LabVertex {
                p: p.to_array(),
                n: n.to_array(),
                uv: uvs[i],
                t: [t.x, t.y, t.z, tangents[i][3]],
            }
        };
        for tri in m.indices.as_chunks::<3>().0 {
            tris.push(tri.map(vertex));
            if tris.len() > MAX_MESH_TRIANGLES {
                return Err(bad("more triangles than the lab renders"));
            }
        }
    }
    if tris.is_empty() {
        return Err(bad("the model has no triangles"));
    }
    // Fit the bounding sphere (centre of the box, farthest vertex) to the unit sphere.
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in tris.iter().flatten() {
        lo = lo.min(Vec3::from(v.p));
        hi = hi.max(Vec3::from(v.p));
    }
    let centre = (lo + hi) * 0.5;
    let radius = tris
        .iter()
        .flatten()
        .map(|v| (Vec3::from(v.p) - centre).length())
        .fold(0.0f32, f32::max);
    if !(radius.is_finite() && radius > 1e-9) {
        return Err(bad("the model has no extent"));
    }
    for v in tris.iter_mut().flatten() {
        v.p = ((Vec3::from(v.p) - centre) / radius).to_array();
    }
    Ok(LabMesh::new(tris))
}

/// The mesh of a model file in the repository's `assets/models` (tests and benchmarks).
///
/// # Errors
/// As [`load_model`].
pub fn default_model_mesh(file: &str) -> Result<LabMesh, LabError> {
    load_model(&crate::lab::default_models_dir(), file).map(|m| m.mesh)
}

/// Copy channel `c` of an RGBA texture into the red channel (the lab reads maps from red).
fn channel_to_red(t: &ImportedTexture, c: usize) -> ImportedTexture {
    let mut rgba8 = t.rgba8.clone();
    for px in rgba8.as_chunks_mut::<4>().0 {
        px[0] = px[c];
    }
    ImportedTexture {
        width: t.width,
        height: t.height,
        rgba8,
    }
}

/// Map glTF material `index` onto the lab material model: factors as authored, albedo as sRGB,
/// normal and occlusion maps as is, roughness from the green and metallic from the blue channel of
/// the metallic-roughness map.
pub fn material_from_model(
    model: &ImportedModel,
    index: usize,
    name: &str,
) -> Option<MaterialData> {
    let m = model.materials.get(index)?;
    let tex = |i: Option<usize>| i.and_then(|i| model.textures.get(i));
    let unit = |v: f32| v.clamp(0.0, 1.0);
    let mr = tex(m.metallic_roughness_texture);
    Some(MaterialData {
        name: name.to_owned(),
        file: MaterialFile {
            version: crate::material_file::MATERIAL_VERSION,
            base_color: [m.base_color[0], m.base_color[1], m.base_color[2]],
            roughness: unit(m.roughness),
            metallic: unit(m.metallic),
            emissive: m.emissive.map(|c| c.max(0.0)),
            height_scale: 0.3,
            normal_strength: m.normal_scale.clamp(0.0, 4.0),
            relief: Relief::Auto,
            parallax_scale: 0.0,
            use_ao: true,
            depth: None,
            self_shadow: None,
            anti_tile: None,
            maps: None,
        },
        albedo: tex(m.texture).cloned(),
        normal: tex(m.normal_texture).cloned(),
        roughness: mr.map(|t| channel_to_red(t, 1)),
        metallic: mr.map(|t| channel_to_red(t, 2)),
        ao: tex(m.occlusion_texture).cloned(),
        height: None,
        source: None,
        mesh: None,
        mips: Default::default(),
    })
}

/// Import `dir/file` as a lab model. `file` is a plain relative path (no `..`, no absolute path).
///
/// # Errors
/// [`LabError::Model`] for an unsafe path or an import failure, [`LabError::BadModel`] for an
/// empty or oversized model.
pub fn load_model(dir: &Path, file: &str) -> Result<LabModel, LabError> {
    let wrap = |source: ImportError| LabError::Model {
        file: file.to_owned(),
        source,
    };
    check_uri(file, Some(dir)).map_err(wrap)?;
    let model = import_gltf_path(&dir.join(file)).map_err(wrap)?;
    let mesh = mesh_from_model(&model, file)?;
    let stem = Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    let material = model
        .meshes
        .iter()
        .find_map(|m| m.material)
        .and_then(|i| material_from_model(&model, i, stem));
    Ok(LabModel { mesh, material })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit quad in the xy plane facing +z with u along +x and v down (-y).
    type Quad = ([[f32; 3]; 4], [[f32; 3]; 4], [[f32; 2]; 4], [u32; 6]);

    fn quad() -> Quad {
        (
            [
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
            ],
            [[0.0, 0.0, 1.0]; 4],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            [0, 3, 2, 0, 2, 1],
        )
    }

    #[test]
    fn tangents_follow_u_and_the_bitangent_follows_minus_v() {
        let (p, n, uv, idx) = quad();
        for t in compute_tangents(&p, &n, &uv, &idx) {
            // u grows along +x; v grows downwards, so the bitangent n x t points up (+y).
            assert!((t[0] - 1.0).abs() < 1e-6 && t[1].abs() < 1e-6 && t[2].abs() < 1e-6);
            assert_eq!(t[3], 1.0);
        }
        // Mirroring u flips the handedness and the tangent.
        let mirrored: Vec<[f32; 2]> = uv.iter().map(|c| [1.0 - c[0], c[1]]).collect();
        for t in compute_tangents(&p, &n, &mirrored, &idx) {
            assert!(t[0] < -0.99);
            assert_eq!(t[3], -1.0);
        }
    }

    #[test]
    fn degenerate_uvs_still_give_a_perpendicular_tangent() {
        let (p, n, _, idx) = quad();
        for t in compute_tangents(&p, &n, &[[0.0, 0.0]; 4], &idx) {
            assert!(t[2].abs() < 1e-6);
            assert!((t[0] * t[0] + t[1] * t[1] - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn unsafe_paths_and_missing_files_are_typed_errors() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        for file in ["../x.glb", "/abs.glb", "a%20b.glb"] {
            assert!(matches!(
                load_model(dir, file),
                Err(LabError::Model {
                    source: ImportError::UnsupportedUri(_),
                    ..
                })
            ));
        }
        assert!(matches!(
            load_model(dir, "nope.glb"),
            Err(LabError::Model { .. })
        ));
    }

    #[test]
    fn asset_ids_come_from_the_path_below_assets() {
        let a = model_asset_id("rounded_cube.glb").unwrap();
        assert_eq!(a, AssetId::from_key("models/rounded_cube.glb").unwrap());
        assert_eq!(a, AssetId::from_key(r"./Models\Rounded_Cube.glb").unwrap());
        assert_ne!(a, material_asset_id("rounded_cube.glb").unwrap());
    }

    #[test]
    fn an_empty_model_is_rejected() {
        let e = mesh_from_model(&ImportedModel::default(), "x.glb").unwrap_err();
        assert!(matches!(e, LabError::BadModel { .. }));
    }
}
