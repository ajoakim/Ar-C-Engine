# Phase 48: glTF/GLB in the lab and assets convention - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; decisions from ROADMAP Phase 48, REQUIREMENTS IMP-01..04 and the user's additions (checked-in Blender script and sample GLB, GPU parity, no workarounds, look at the PNG).

<domain>
## Phase Boundary
`extensions/conventional-3d` (`import.rs` material and tangent reading, new `lab_mesh`, `lab` slots and mesh hit, `lab_gpu` sixth buffer, `lab_pbr.wgsl` mesh path, `model.sheet.ron`, goldens, tests), top-level `assets/` (README, `blender/make_lab_sample.py`, `models/rounded_cube.glb`), ADR-0063, docs. No planetary code, no new dependency.
</domain>

<decisions>
## Implementation Decisions
- The mesh rides in `MaterialData` (`mesh: Option<Arc<LabMesh>>`) so `render_sheet`, `GpuSheet::new`, the viewer and the CLI keep their signatures; `load_sheet_slots` adds the model folder.
- Both renderers ray-cast triangles (brute force, 20 000 cap) and share the unchanged `shade` through a `Geo` hit frame; the sphere path keeps its exact arithmetic so old goldens stay byte-identical.
- The model is normalised to the unit bounding sphere, so camera, light rig and goldens need no new parameters.
- glTF material -> lab material: factors as authored, roughness from G and metallic from B of the metallic-roughness map copied to red, occlusion R, normal and albedo as is. `file_material: false` lets a mesh wear any named material.
- Tangents: read `TANGENT`, else compute (glTF convention); a test pins the computation against Blender's tangents.
- Assets convention lives in top-level `assets/`; the starter materials stay in the extension.
- IMP-04: scene files reference assets by `AssetId` (v5 of the path below `assets/`); `model_asset_id` and `material_asset_id` give the same id a sheet's path gives.
- Blender is only needed to regenerate the sample; the GLB is checked in and no test runs Blender.
</decisions>

<deferred>
BVH and per-triangle materials; emissive map and alpha; resolving scene asset ids against files (Phase 49); moving the starter materials to `assets/materials`; a `--models` CLI flag; Linux GPU golden regeneration from lavapipe (seeded from the CPU image).
</deferred>
