# Phase 25: Light model and cascaded shadows - Context

**Gathered:** 2026-12-06
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 25, REQUIREMENTS LIGHT-01/02 and SHAD-01..06, Phase 22 (frame graph, ADR-0034), Phase 23 (caps, GPU timing, ADR-0035) and Phase 24 (instancing, ADR-0036). No user prompts. Baselines confirmed green before any edit: Phase 22/23/24 suites (`engine-render-wgpu`, `engine-sdk`, `conventional-3d`) pass on this machine with default caps and with `ARC_GPU_CAPS=none`.

<domain>
## Phase Boundary

Sun shadows in the general renderer. Lights (directional, point, spot) are declared in the scene and reach the lit shader; a cascaded depth-only pass is a frame-graph pass with its own flag and GPU time; screen-space contact shadows add contact detail behind a flag; the planetary app feeds sun direction and ranges through the same generic settings. The engine core stays planet-independent; `engine-render` stays GPU-type-free; no ECS.
</domain>

<decisions>
## Implementation Decisions

- **Lights.** The existing `SceneState.light` (a `DirectionalLight`) stays the primary sun and the only shadow caster, so a scene with one directional light is byte-identical to before. New `SceneState.lights: Vec<Light>` (enum `Directional`, `Point`, `Spot`, world-space `WorldPos`, at most 16) adds to it. Extraction produces camera-relative `ExtractedLight`s on `RenderScene.lights`; the runtime hands them to the backend with `RenderBackend::set_lighting` (default no-op, like `set_instances`), so `FramePacket` and every existing packet literal stay unchanged.
- **BRDF input contract.** Per light, in camera-relative space: `radiance = colour * intensity * attenuation * spot`, `diffuse = albedo * radiance * max(dot(N, L), 0)`, optional Blinn-Phong highlight with the sun's specular strength (exponent 40). Point and spot attenuation is inverse square with a smooth range window (`clamp(1 - (d/range)^4, 0, 1)^2 / max(d^2, 0.01)`); spot adds `smoothstep(cos_outer, cos_inner, cos_angle)`. The CPU twin lives in `engine-render` (`light.rs`) and is the parity reference of the GPU shader. No unit conversion (no 1/pi), to keep the single-sun look unchanged.
- **Shadow settings are generic**: `ShadowSettings` (enabled, cascade count 1..=4, resolution, max distance, split lambda, caster distance, normal bias, depth bias, blend fraction, strength) plus `ContactShadowSettings` (enabled, ray length, steps, thickness, strength) on `SceneState.shadows` / `.contact_shadows`, default off. Off by default so every existing golden is bit-identical.
- **Cascade math is a pure CPU function** (`engine-render/src/shadow.rs`): practical split scheme (log/uniform blend), per-cascade bounding-sphere fit (rotation stable), orthographic light matrix in camera-relative space, texel snapping done in f64 from the camera's world position so shadow texels stay fixed in the world as the camera moves. Property tests: coverage, monotonic splits, snapping invariance.
- **GPU**: one depth array texture (`Depth32Float`, layers = cascades), one depth-only render pass per cascade, all stamped as one graph pass `shadow-cascades` (declared before `scene`, read by `scene` and the instance draws). Casters: every lit draw of the packet (morph layouts included) and every instance of every bucket (identity visible list, not the camera-culled list). Unlit draws do not cast. The frame bind group (group 0) gains a lights uniform, a shadow uniform, the depth array and a comparison sampler; with shadows off it binds a 1x1 dummy and the shader branch is skipped.
- **Sampling**: 3x3 hardware-compare PCF, normal-offset bias scaled by cascade texel size and sin(theta), slope-scaled depth bias, distance based blend over the last `blend_fraction` of each cascade slice.
- **Deferred (atmosphere) path.** With the physical atmosphere the lit shader writes unlit albedo and the sky pass lights it. Shadows then scale the albedo by `mix(1 - strength, 1, visibility)` (a documented approximation of "sun term only"); feeding the shadow term into the sky pass's sun visibility is deferred. Same for contact shadows.
- **Contact shadows**: a graph pass `contact-shadows` after the instance draws; fullscreen triangle, ray-marches the depth buffer toward the sun with a fixed step count, multiplies the scene colour by `mix(1 - strength, 1, visibility)` through a multiply blend. Behind a flag.
- **Planetary**: the app sets `SceneState.shadows` from its sun direction; ranges come from camera altitude (on near the ground, off above a configured altitude). Flag `--shadows` (on/off), planet knowledge only in `planetary-app`, never in core.
- **Tests**: GPU tests skip on `capabilities().software` and adapters containing "paravirtual"; image checks use relationships (shadowed pixel darker than lit pixel) or the existing per-machine golden pattern, never hard-coded cross-machine hashes.
- New ADR (0037) and `docs/sdk-usage.md` entries for every new flag and env var. No new dependencies.

### Claude's Discretion
Uniform layouts, shader file layout, test-scene geometry, default numeric values.
</decisions>

<code_context>
## Existing Code Insights
`crates/engine-render` (scene, material, graph, backend trait, instancing), `crates/engine-render-wgpu` (backend.rs render loop, frame_graph.rs pass list, pipeline.rs layouts, shaders/lit_textured.wgsl, instancing.rs), `crates/engine-sdk` (SceneState, Runtime), `extensions/conventional-3d` (reference app and `grid_batch`, `plane_mesh`, `cube_mesh`), `extensions/planetary/planetary-app` (sun handling in `lib.rs`, flags in `examples/planetary_flight.rs`). Cargo target dir C:/development/gate-target; no push by agents; never name the reference game of local-research/.
</code_context>

<specifics>
## Specific Ideas
Render and VIEW: the conventional scene with visible cascades (debug tint), a cm-scale prop beside a hundreds-of-metre structure, contact shadows on and off, and the planetary app near the ground with sun shadows.
</specifics>

<deferred>
## Deferred Ideas
Point/spot shadows, clustered lighting (Phase 26), SSAO and GI staging (Phase 26), shadow-term in the atmosphere pass (sun visibility channel), per-cascade caster culling, soft (PCSS) shadows.
</deferred>
