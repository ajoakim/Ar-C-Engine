# ADR-0039: Global illumination stages and the probe volume

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: GI-01, GI-02 / Phase 26
- Related: ADR-0029 (ray tracing spike), ADR-0035 (compute framework), ADR-0038

## Context

Ambient light is one constant colour per frame. Full global illumination is a large, risky area; the engine needs a staged path whose first step is cheap and replaces the constant without committing to the later steps.

## Decision

GI is staged. Each stage names what it needs from the renderer; only stage 1 is in v1.4.

| Stage | Technique | Needs | Status |
|-------|-----------|-------|--------|
| 1 | Baked or CPU-computed irradiance probes (L1 spherical harmonics on a regular grid) | a storage buffer and a trilinear lookup in the lit shader | delivered (Phase 26) |
| 2 | Dynamic irradiance probes (compute relight of the same volume from the sky, sun and lights) | the compute framework, a probe update budget, light visibility | out of v1.4 |
| 3 | Voxel or SDF cone tracing | scene voxelisation or distance fields, a 3D texture pool, much more memory | out of v1.4 |
| 4 | Screen-space GI and reflections | a depth and normal history, a denoiser; no off-screen light | out of v1.4 |
| 5 | Hardware ray-traced GI | the opt-in ray-query spike (ADR-0029) grown to bounces | out of v1.4 |

**Stage 1.** `ProbeVolume` is a grid of at most 4096 probes in scene-local space. Each probe stores four RGB coefficients already convolved with the cosine lobe: the ambient seen by normal `n` is `max(c0 + c1 n.y + c2 n.z + c3 n.x, 0)`, so a uniform sky of radiance L bakes to `c0 = L` and nothing else. `bake_probe_volume` projects a sky function over 128 to 512 Fibonacci directions per probe and zeroes the directions blocked by occluder boxes (deterministic). The lit shader interpolates the eight surrounding probes and uses the result in place of `frame.ambient.xyz` when `ext.mode.w` is set; the volume is re-uploaded only when its id changes. `SceneState::probes` plus `SceneState::probe_settings` (`enabled`, `strength`) drive it; with no volume, or the setting off, the old constant ambient is used unchanged (the fallback; all goldens are bit-identical). The GPU render of a baked volume agrees with the CPU `ProbeVolume::evaluate` within 0.51 of 255.

## Consequences and limits

- Probes are sky visibility only: no bounce light, no sun or local light contribution, no emissive. A probe inside an occluder is black. The volume is clamped at its edge, so geometry outside it gets the edge probe's ambient (the roof in the reference picture shows this).
- Occluders are boxes; the volume is static (a new volume or an `id` change re-uploads).
- Instanced draws and the planetary shaders keep the constant ambient.
