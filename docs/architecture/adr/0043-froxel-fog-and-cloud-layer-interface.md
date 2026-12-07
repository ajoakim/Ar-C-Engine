# ADR-0043: Froxel volumetric fog and the cloud layer interface

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: VOL-01 to VOL-04 / Phase 28
- Related: ADR-0034 (frame graph), ADR-0035 (compute), ADR-0037 (cascaded shadows), ADR-0038 (clustered lights), ADR-0040 (TAA)

## Context

Light shafts and depth haze need a participating medium that sees the sun's cascade shadows and the scene lights, and that composes with TAA and the atmosphere.

## Decision

**Froxel grid in storage buffers (VOL-01).** `PostSettings::fog: Option<FogSettings>` (None by default: no pass exists, the frame is bit-identical). A view-aligned grid (default 64x36x48, exponential slices between `near_m` and `max_distance_m`) held in flat storage buffers, no 3D textures. Kernels: `fog-inject` (density and albedo from the uniform density and height `FogLayer`s), `fog-light` (sun through the cascade shadow map with the lit shader's cascade blend, extra lights through the uniform list, pool loop or Phase 26 cluster lists, constant ambient, Henyey-Greenstein phase), `fog-integrate` (front to back per column, energy-conserving slice integral, scattering and transmittance). Then `fog-apply` blends `scene * T + L` (One, SrcAlpha) onto the composite after `sky`, so the atmosphere is applied first and the fog second; geometry reads the volume at its depth, sky pixels at the far end. Needs the HDR chain and compute; otherwise the fog is skipped.

**Temporal filtering with TAA (VOL-02).** The light kernel jitters the depth inside each slice (Halton by frame index) and blends the previous volume reprojected through `prev_view_proj` and the camera motion; history is dropped on `history_reset`, a resize, a grid change and any frame without fog. `engine_render::fog_integrate_ray` is the CPU twin; the GPU volume matches it to 2e-6.

**Measured cost (VOL-03).** Each pass is timed under its name (`fog-inject`, `fog-light`, `fog-integrate`, `fog-apply`). Light shafts appear with shadows on and fog on; see `gpu_fog.rs`.

**Clouds (VOL-04).** Planet clouds stay in the planetary-aware sky pass because they need the planet shell and cover map. The core only exposes the generic `FogLayer` (a height slab with density and falloff) that the inject kernel consumes; a raymarched cloud layer would register through that interface later. No cloud rewrite in this phase.

## Alternatives Considered

- 3D textures for the volume: storage buffers avoid the extra binding kinds and format support questions.
- A single-pass raymarch per pixel: cost scales with resolution and cannot share the temporal history.

## Consequences

- Local-light shadows are not in the fog. The sky-view table does not feed the fog ambient (the frame ambient does). Fog is skipped without compute.

## Evidence

`fog_gpu.rs` (CPU parity, closed-form apply, bit-identical off and fallback, history rules), `gpu_fog.rs` (shafts with and without shadows, per-pass timings, TAA with a moving camera).
