# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-14
**Milestone:** v1.16 Demonstration foundations
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule: no workarounds, every cause is found (a skipped test or a loosened tolerance is not a fix); CPU is truth with parity tests for every GPU path; GPU tests skip without an adapter unless `ARC_REQUIRE_ADAPTER=1` and CI enforces them where an adapter exists (lavapipe Linux, WARP Windows); `engine-render` stays GPU-type-free and `cargo xtask check-deps` passes; hashes that depend on libm are not pinned across platforms; `Instant` only in `telemetry.rs` and `*_bench.rs`; every new flag, env var and key is named in `docs/sdk-usage.md`; the game found in `local-research/` is never named; pictures are rendered and looked at before a feature is called done; nothing is pushed in this run. Archive of v1.15: `milestones/v1.15-REQUIREMENTS.md`.

## v1.16 Requirements

### SCT: Instance scatter and foliage (Phase 83)
- [x] **SCT-01**: `conventional-3d::scatter` places instances deterministically from a seed over a rectangle: jittered-grid candidates, a minimum spacing that holds for every kept pair, a density, a height-and-slope mask given as a function, scale, yaw and tilt ranges; same seed gives the same bits, another seed another layout
- [x] **SCT-02**: Procedural foliage meshes (conifer, broadleaf, grass tuft of crossed blades, rice clump) with normals, UVs and vertex counts that suit instancing
- [x] **SCT-03**: A scattered forest and meadow are drawn through the existing instance batches (CPU and GPU cull) on the hardware and software adapters; picture rendered, looked at and kept in `docs/images`
- [x] **SCT-04**: docs and ADR-0099 (what is not done: wind, billboards, per-instance colour)

### LOD: Mesh level of detail (Phase 84)
- [x] **LOD-01**: `conventional-3d::mesh_lod` simplifies an indexed mesh by vertex clustering to a requested ratio, deterministically, keeping bounds and winding, with a measured error bound
- [x] **LOD-02**: A level chain with a screen-size selection rule and hysteresis (no flicker on a distance that oscillates inside the band)
- [x] **LOD-03**: Instance batches split per level every frame (`LodBatch::select`), the forest of Phase 83 uses it and draws fewer triangles at the same picture within a stated difference; ADR-0100

### IBL: Image-based lighting (Phase 85)
- [x] **IBL-01**: `engine-render` builds an environment (order-2 spherical-harmonic irradiance plus a roughness-prefiltered specular map) from a radiance function or an equirectangular image on the CPU, no GPU types; irradiance of a constant sky is that constant, energy is conserved within a stated bound
- [x] **IBL-02**: The lit shader samples it for ambient diffuse and specular reflection; GPU equals the CPU twin within a stated tolerance on the hardware and the software adapters; a storage buffer, no new texture binding
- [x] **IBL-03**: `SceneState::environment` in `engine-sdk`; sphere sheet picture for roughness 0 to 1, metal and dielectric, looked at; docs and ADR-0101

### MAT: glTF PBR materials on import (Phase 86)
- [x] **MAT-01**: Importing a glTF material keeps base colour, normal, occlusion and metallic-roughness maps and factors: the maps are repacked to the engine's occlusion-roughness-metallic layout (any size mix) and uploaded as a PBR material
- [x] **MAT-02**: Tests: repack channels, mixed sizes, missing maps, factors, normal scale; a GLB with all maps renders like its hand-built `PbrMaterialDesc`
- [x] **MAT-03**: Emissive and alpha mode judged: emissive implemented in the lit path or recorded as not done with the reason; ADR-0102

### WTR: Water surface (Phase 87)
- [x] **WTR-01**: `engine-render` water shading as a CPU function: Fresnel blend of an environment reflection and a refracted background, depth absorption, shoreline foam from the depth difference, animated wave normals; no GPU types
- [x] **WTR-02**: A GPU pass over scene colour and depth equals the CPU twin within a stated tolerance on the hardware and the software adapters
- [x] **WTR-03**: `PostSettings::water` (plane height, colours, waves, foam; part of the HDR post chain like the fog); a pond picture with a shore, looked at (a river is the same plane; no separate picture); not drawn when absent; ADR-0103

### CNT: Content pipeline (Phase 88)
- [ ] **CNT-01**: Asset sidecar files (`<asset>.asset.ron`: licence as SPDX id, author, source, generator, attribution) with a parser and validator in `conventional-3d`
- [ ] **CNT-02**: A test fails when a committed asset under `extensions/conventional-3d/assets` has no sidecar or an unknown licence; the content note in `docs/` describes headless GLB generation and licence handling; ADR-0104

### GAT: Milestone gate (Phase 89)
- [ ] **GAT-12**: README, `docs/limitations.md`, `docs/sdk-usage.md`, wiki pages and the ADR index updated; the gates pass
- [ ] **GAT-13**: Milestone audit, archive, MILESTONES and RETROSPECTIVE entries, annotated tag `v1.16` (nothing pushed)
