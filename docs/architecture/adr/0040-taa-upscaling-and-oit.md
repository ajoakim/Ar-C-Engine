# ADR-0040: Temporal anti-aliasing, temporal upscaling and order-independent transparency

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: TAA-01 to TAA-04, OIT-01, OIT-02 / Phase 27
- Related: ADR-0034 (frame graph), ADR-0035 (compute framework and timing), ADR-0037 (shadows)

## Context

Edges alias and the engine cannot lower its shading cost by rendering fewer pixels. Transparent draws need a per-draw sort that is wrong for intersecting and overlapping surfaces.

## Decision

**TAA (`PostSettings::taa`, off by default).** The projection is shifted by a Halton(2, 3) sub-pixel offset each frame: a clip-space translation (`clip.xy += j * clip.w`) multiplied onto each scene draw's matrix and the instance view-projection, never onto shadow casters or culling. A `velocity` pass (Rg16Float, internal size) reprojects static geometry from the depth buffer with `PostSettings::prev_view_proj` (the runtime keeps the last frame's camera-relative view-projection) and the f64 camera delta `camera_motion_m`, removing the jitter from both ends; draws that move by themselves are reported through `SceneState::taa_motion` (`DrawMotion`, the previous mvp) and drawn over those vectors. The `taa` pass runs after `composite`, on the tone-mapped image: it clips last frame's output (reprojected with the velocity) to the min/max colour box of the 3x3 neighbourhood and blends with a weight that drops from 0.95 to 0.80 as the motion grows to 4 pixels. `engine_render::taa_resolve` is the CPU twin. The history is dropped on the first frame, a resize, a render-scale change, `SceneState::taa_cut` (a one-frame flag for camera cuts and teleports), an origin rebase the f64 delta cannot bridge, and optionally `TaaSettings::cut_distance_m` (default 0 = off: planetary flight legitimately moves kilometres per frame).

**Upscaling (`TaaSettings::render_scale`, 0.5 to 1.0).** The depth buffer, HDR chain, AO, OIT, instancing and velocity run at `ceil(display * scale)`; `taa`, `grade` and the overlay run at the display size. The jitter sequence lengthens as the scale drops (8 phases native, up to 64). Each display pixel takes the nearest internal pixel and a new-sample weight `exp(-3 d^2)` of the distance `d` (internal pixels) from the jittered sample to the display pixel centre, so the accumulation reconstructs detail instead of blurring it.

**OIT (`SceneState::oit`, off by default, needs `post`).** Weighted blended OIT (McGuire and Bavoil, 2013, equation 10): draws with a base-colour alpha below 1 leave the packet; they are drawn into an Rgba16Float accumulation target (additive) and an R16Float revealage target (multiplied) with the depth buffer tested and not written (`fs_oit` in the lit shader, view depth `1/position.w`), and an `oit-resolve` pass blends `accum.rgb / accum.a` over the HDR image with factors `One / SrcAlpha`. The weight is `a * clamp(0.03 / (1e-5 + (z/200)^4), 0.01, 3000)` for view depth `z` (equation 10 of the paper with a depth scale of 200). `engine_render::oit_*` are the CPU references. Layouts without an `fs_oit` variant (instanced, colour morph) draw as opaque.

## Alternatives Considered

- Per-draw sorting: wrong for overlap and intersection. Kept as the default when OIT is off.
- Depth peeling: exact but N passes.
- A spatial upscaler (FSR 1 style): no jitter, softer than temporal reconstruction, and no history to reject.

## Consequences

- OIT is an approximation: on the 3-layer test scene it differs from sorted blending by up to 45/255 because the weights favour near layers. The depth scale 200 is fixed.
- Moving draws need the app to report them; unreported movers get camera-only vectors (a smear the clamp mostly removes).
- TAA samples the tone-mapped image, so the HDR pyramids and the exposure state are not jittered by the history.
- Per-pass GPU times: `velocity`, `taa`, `oit-accum`, `oit-resolve`.

## Evidence

`crates/engine-render-wgpu/tests/taa_gpu.rs` (edge coverage error 0.40 without TAA, 0.05 with; trail rejected in one frame; reset equals a history-less frame; error against a 4x supersampled reference at scale 0.5: 0.0087 against 0.0139 for a plain stretch, at 0.7: 0.0069 against 0.0087), `oit_gpu.rs` (GPU against the CPU resolve within 0.65/255, draw-order independence).
