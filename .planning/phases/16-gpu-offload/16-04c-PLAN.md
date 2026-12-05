---
phase: 16-gpu-offload
plan: 04c
type: execute
wave: 2
depends_on: [16-04a]
files_modified:
  - crates/engine-render/src/post.rs
  - crates/engine-sdk/src/runtime.rs
  - crates/engine-render-wgpu/src/{lib.rs,denoise.rs,post.rs,rt/trace.rs}
  - crates/engine-render-wgpu/src/shaders/{rt.wgsl,rt_denoise.wgsl}
  - crates/engine-render-wgpu/tests/denoise_gpu.rs
  - docs/sdk-usage.md
autonomous: true
requirements: [G-04]

must_haves:
  truths:
    - "With `denoise` in the RT mode list (`--rt all,denoise`, `ARC_ORBIT_RT=all,denoise`) the ray-traced visibility is accumulated over frames with reprojection and filtered; `all` alone does not turn it on (default off)."
    - "On a static camera the per-pixel temporal standard deviation of the shadowed region over 30 frames drops versus denoise off (stated factor, measured in a GPU test)."
    - "The fjord and Himalaya crops of the RT review set show no blotchy grain from sampling noise and the dashed bright line along reflected shores is gone (viewed, compared with the 16-04a baseline crops)."
    - "No ghost trail behind a moving camera or a moving sun in the flight.path replay (viewed frames)."
    - "gpu_denoise_ms is measured at 1080p and reported; RT output without the token is identical to the 16-04a RT baseline and raster output with RT off is byte-identical."
  artifacts:
    - path: "crates/engine-render-wgpu/src/denoise.rs"
      provides: "history textures, temporal accumulation and spatial filter passes, blue-noise texture generation"
    - path: "crates/engine-render-wgpu/src/shaders/rt_denoise.wgsl"
      provides: "reprojection, neighbourhood clamp, accumulation, depth-aware filter, reflection hole fill"
    - path: "crates/engine-render-wgpu/tests/denoise_gpu.rs"
      provides: "temporal variance, off-equals-before and history reset tests"
  key_links:
    - from: "crates/engine-sdk/src/runtime.rs"
      to: "PostSettings::camera_motion_m"
      via: "f64 camera position delta, subtracted in f64 then cast, set next to inv_view_proj"
      pattern: "camera_motion_m"
    - from: "PostChain::record"
      to: "Denoiser::record"
      via: "runs after the RT trace when RayTracingSettings::denoise, writes stamps 12/13 (tag 16)"
      pattern: "denoise"
    - from: "fs_sky bind group 2"
      to: "denoised visibility texture"
      via: "rt read bind group built from the denoiser output view instead of the raw trace view"
      pattern: "layout_rt_read"
---

<objective>
Temporal denoiser for the ray-traced visibility (16-04 task 4; user decision 2026-12-04: 16-04c, parallel with b and d). A general post pass in `engine-render-wgpu`: blue-noise sampling, history with reprojection from camera-relative frames, neighbourhood clamp, a depth-aware spatial filter, and a hole fill for rejected reflection hits. Off by default.

Purpose: 17-01 review found grainy penumbrae, blotchy patches and a dashed shoreline line; ADR-0029 lists a denoiser as a production requirement.
Output: the pass, its settings token, tests, measured ms, viewed before/after crops.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@.planning/phases/16-gpu-offload/16-RESEARCH.md
@.planning/phases/16-gpu-offload/16-04a-SUMMARY.md
@.planning/phases/17-ray-tracing-spike/17-01-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md
@crates/engine-render-wgpu/src/rt/trace.rs
@crates/engine-render-wgpu/src/shaders/rt.wgsl

Rules: cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/; no `unsafe`; no new crate (blue noise generated in code, no `image` or noise crate). Visual feature: render PNGs offscreen and view them yourself before asking the user to look. The RT review set, commands and baseline (target/rt-baseline/) are in 16-04a-PLAN.md / 16-04a-SUMMARY.md. File ownership in wave 2: 16-04b owns `rt/scene.rs` and `rt/gpu_tests.rs`; 16-04d owns `engine-render` scene/graph/backend, `engine-render-wgpu/src/backend.rs`, the existing GPU test files and all planetary files. This plan must not edit those: the enable switch is a token in `RayTracingSettings::from_mode` (so `--rt` and `ARC_ORBIT_RT` pick it up without app edits) and new tests go in a new file. Any `FramePacket { .. }` literal in the new test file must end with `..Default::default()`; `PostSettings` and `RayTracingSettings` literals elsewhere already use `..` so new fields break nothing.

<interfaces>
crates/engine-render/src/post.rs:
```rust
pub struct RayTracingSettings { pub shadows: bool, pub ambient_occlusion: bool, pub reflections: bool, pub shadow_samples: u32, pub ao_samples: u32, pub ao_radius_m: f32, pub frame: u32 }
impl RayTracingSettings { pub fn all() -> Self; pub fn from_mode(s: &str) -> Option<Self> /* "shadows","ao","reflections","all", comma list */ }
// PostSettings: has Default; runtime sets inv_view_proj and z_near per frame
```
crates/engine-sdk/src/runtime.rs (frame path, around line 164):
```rust
let post = match &self.scene.post { Some(p) => { p.validate()?; let mut p = p.clone(); p.inv_view_proj = scene.view_proj.inverse(); p.z_near = self.scene.camera.z_near; Some(p) } None => None };
self.backend.set_post(post.as_ref());
```
`scene.view_proj` is projection times rotation-only view (camera at the origin, camera-relative f32).
crates/engine-render-wgpu/src/rt/trace.rs: `VIS_FORMAT = Rgba8Unorm` (visibility), `REFL_FORMAT = Rgba32Float` (reflection hit), `RtTrace::new(device, size)`, `views() -> (&TextureView, &TextureView)`, `record(..)`.
crates/engine-render-wgpu/src/shaders/rt.wgsl: `fn ign(p: vec2<f32>, frame: f32) -> f32` (interleaved gradient noise, used at line ~83 with `post.r0.w` as frame).
crates/engine-render-wgpu/src/post.rs: `PostChain::record(.., rt_inputs: Option<(&RtTrace, &Tlas)>)`; group 2 of the sky pass (`layout_rt_read`) binds the RT textures, `rt_dummy` when off; after 16-04a: stamps 12/13 with tag bit 16 decode to `denoise_ms`, nothing writes them yet.
The planetary app already advances `RayTracingSettings::frame` every frame (`frame: self.frames + 1`).
</interfaces>
</context>

<tasks>

<task type="auto" tdd="true">
  <name>Task 1: Settings, camera motion, blue noise</name>
  <files>crates/engine-render/src/post.rs, crates/engine-sdk/src/runtime.rs, crates/engine-render-wgpu/src/{lib.rs,denoise.rs,rt/trace.rs}, crates/engine-render-wgpu/src/shaders/rt.wgsl</files>
  <behavior>
    - `from_mode("all")` has `denoise == false`; `from_mode("all,denoise")` and `from_mode("shadows,denoise")` set it; `from_mode("denoise")` alone returns the same as an empty RT set (denoise without effects does nothing).
    - Blue-noise generator: 64x64 output is a permutation of 0..4096 ranks mapped to u8; deterministic for a fixed seed; its 4-neighbour mean absolute difference is larger than a seeded white-noise permutation of the same size (high-frequency energy).
    - Runtime: two frames with the camera moved by (1000.25, 0, -3.5) m at a 6.4e6 m position give `camera_motion_m` equal to that delta within 1e-3 m (f64 subtraction before the cast); the first frame gives zero motion and sets a `history_reset` flag.
  </behavior>
  <action>(a) `RayTracingSettings::denoise: bool` (default false, not in `all()`), token `denoise` in `from_mode`. (b) `PostSettings::camera_motion_m: [f32; 3]` and `PostSettings::history_reset: bool` (doc: set by the runtime, apps leave them default). In runtime.rs keep `prev_camera_pos: Option<DVec3>` (world position of the camera in the root frame, the same f64 position extraction subtracts) and set `p.camera_motion_m = (cur - prev).as_vec3()` and `p.history_reset = prev.is_none() || resized`, next to `inv_view_proj`. This is generic: any app gets correct reprojection. (c) New module `denoise.rs` (declared in lib.rs): `fn blue_noise_64(seed) -> Vec<u8>` by void-and-cluster (Gaussian energy, sigma 1.5, toroidal), run once and uploaded as a 64x64 R8Unorm texture owned by `PostChain` (it has the device and queue; `RtTrace::new(device, size)` has no queue and its call site is in backend.rs, which 16-04d owns), passed to `RtTrace::record` as a texture view. (d) rt.wgsl/trace.rs: when a uniform flag `denoise` is set, the per-pixel rotation uses the blue-noise texel at `(pixel + R2(frame) * 64) mod 64` instead of `ign`; when the flag is clear the shader takes exactly today's `ign` path so the RT output without the token is unchanged (add the texture binding to the trace bind group in both cases, a 1x1 dummy is not needed since the texture always exists).</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render -p engine-sdk && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --lib denoise</automated></verify>
  <done>Token, motion and blue-noise tests pass; RT path without the token unchanged.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Temporal accumulation and spatial filter pass</name>
  <files>crates/engine-render-wgpu/src/{denoise.rs,post.rs}, crates/engine-render-wgpu/src/shaders/rt_denoise.wgsl, crates/engine-render-wgpu/tests/denoise_gpu.rs</files>
  <behavior>
    - GPU test (hardware adapter, skip on software as `rt_gpu.rs` does): a plate shadowing a sphere (the scene of `a_plate_casts_a_ray_traced_shadow_on_the_sphere_below_it`) at 256x256, shadows with 1 sample, frame counter advancing, static camera: the per-pixel temporal standard deviation of the output over 30 frames (after 8 warm-up frames) in the penumbra region is at most half of the denoise-off value; mean brightness within 2/255 of the off case.
    - Off path: with RT on and no `denoise` token the output is unchanged by the token being absent (a sanity check in the same build; the real proof that the pre-plan RT output is unchanged is the Task 3 comparison with the 16-04a baseline images).
    - History reset: after `history_reset` (or a 2x2 km camera jump) the first frame equals a single-frame result (no blend with stale history).
  </behavior>
  <action>In denoise.rs a `Denoiser` owning: two history textures (Rgba16Float, ping-pong) and the previous frame's depth (R32Float copy) at the trace size, recreated on resize (resize sets reset), the previous rotation-only `view_proj` (kept from the last frame's `inv_view_proj` inverse) and the previous sun and moon directions. Compute passes in rt_denoise.wgsl, 8x8 workgroups: (1) temporal: reconstruct the camera-relative position p from depth and `inv_view_proj` like the sky pass; previous camera-relative position `p_prev = p + camera_motion_m`; project with the previous view_proj; reject history when off-screen, when the previous depth differs by more than 2 percent of the view distance, or on `history_reset`; clamp the history to the 3x3 min/max of the current visibility; blend `mix(history, current, alpha)` with alpha 0.1, raised to 0.5 for the frame after the sun or moon direction changes by more than 0.05 degree (research pitfall 7); never reproject planet-centred f32 positions (pitfall 6). (2) spatial: a 5x5 depth- and normal-aware (g-buffer normal) filter on the accumulated visibility; for the reflection hit texture, a 3x3 hole fill that copies the nearest valid neighbour hit where the centre hit was rejected and at least 3 neighbours with depth within 1 percent are valid (removes the dashed shoreline line; the hit texture itself is never blended over time). In post.rs: when `rt_inputs` is present and `RayTracingSettings::denoise`, record the denoiser after the RT trace inside the timestamp stamps 12/13 (tag 16) and build the group-2 bind group from the denoiser's output views; without the token nothing changes. Tests in the new tests/denoise_gpu.rs.</action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --test denoise_gpu -- --nocapture && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu</automated></verify>
  <done>Variance halved or better in the GPU test, off-equals-before and reset tests pass, all existing RT and golden tests pass.</done>
</task>

<task type="auto">
  <name>Task 3: Review on the RT set and the replay, ms, docs</name>
  <files>docs/sdk-usage.md, .planning/phases/16-gpu-offload/16-04c-SUMMARY.md</files>
  <action>Render the RT review set with `ARC_ORBIT_RT=all,denoise` into target/rt-baseline/after-04c/rt-denoise/ (16-04a command otherwise) and also `ARC_ORBIT_RT=all` into after-04c/rt/ (must equal target/rt-baseline/rt/ within the 16-04a noise floor). Crop the fjord and Himalaya acne regions and the Norway shoreline from baseline and denoised images (scratchpad Python/Pillow), view them (Read the PNGs) and describe what changed; residual blotches that come from the blend-0 BLAS (geometry, not noise) are expected and left to 16-04e, say which is which. Run all GPU measurements of this task with no other 16-04 GPU work active on the machine (16-04b and 16-04d run in the same wave; serialise the GPU runs). Run the `flight.path` replay (absolute paths as in 16-04a) with `--rt all,denoise` and `--dump-frames`/`--dump-every` (check `--help`) for about 10 frames during fast motion and a sun change, view them for ghost trails and smearing. Report gpu_denoise_ms (mean and p99 from the replay CSV and the minimum-of-15 value per pose at 1920x1080); budget target 0.5 ms at 1080p, state the measured value whether or not it meets it. Document the `denoise` token and the runtime-filled `camera_motion_m`/`history_reset` in docs/sdk-usage.md (ADR-0029 changes are made by 16-04d and 16-04e, not here).</action>
  <verify><automated>grep -q "denoise" C:/development/Ar-c_engine/docs/sdk-usage.md && test -f C:/development/Ar-c_engine/.planning/phases/16-gpu-offload/16-04c-SUMMARY.md</automated></verify>
  <done>Viewed before/after crops and replay frames described; ms measured; RT-without-token images equal the baseline; docs updated.</done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| CLI/env mode string to settings | `from_mode` parses a comma list |
| shader indexing of history and noise textures | reprojected coordinates come from depth and matrices |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-16-04c-01 | T | `from_mode` | mitigate | unknown tokens keep today's behaviour (ignored or rejected exactly as the existing parser does) |
| T-16-04c-02 | D | out-of-range texture reads | mitigate | clamp reprojected pixel coordinates to the texture size, reject off-screen history; noise index taken modulo 64 |
| T-16-04c-03 | I | stale history after resize | mitigate | history recreated and reset on resize |
</threat_model>

<verification>
Gates as in 16-04a (`export CARGO_TARGET_DIR=C:/development/gate-target`): fmt check; clippy with and without `--features planetary-app/raytracing`; `cargo test -p engine-render -p engine-sdk`; `cargo test -p engine-render-wgpu` and `--features raytracing`; `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module`; `cargo test -p xtask --locked`; `cargo deny check`; check-deps; check-canary. Raster goldens unchanged.
</verification>

<success_criteria>
Denoiser off by default; temporal variance at most half on a static camera; viewed crops without sampling grain and without the dashed line; no ghosting in the replay; ms measured; raster and RT-without-token output unchanged.
</success_criteria>

<output>
After completion, create `.planning/phases/16-gpu-offload/16-04c-SUMMARY.md`
</output>
