---
phase: 17-ray-tracing-spike
plan: 01
status: complete
---

# 17-01 Summary: experimental ray tracing spike

Hardware ray tracing (wgpu 30 ray queries) works on the Arc B580 on Vulkan: ray-traced sun and moon
shadows, sky visibility and water mirror rays inside the existing deferred lighting step, behind the
`raytracing` cargo feature and `--rt` / `ARC_ORBIT_RT`, off by default. Decision record: ADR-0029.

## Feasibility facts

- wgpu 30.0.2: `EXPERIMENTAL_RAY_QUERY` (Vulkan per the doc; this machine's probe reports it on Vulkan and DX12, WARP included), ray tracing pipelines (Vulkan only), no hit vertex return on the B580. Limits on the B580 Vulkan: 536M BLAS primitives, 16.7M TLAS instances.
- Device opt-in needs the `unsafe fn ExperimentalFeatures::enabled()`; confined to `rt/optin.rs`, the crate's lint table became `unsafe_code = "deny"` (all other crates stay `forbid`).
- WGSL ray queries: `enable wgpu_ray_query;`, inline queries in compute and fragment, no recursion.

## Measured (Arc B580, Vulkan, 1920x1080, clouds on; GPU timestamps, minimum of 16 frames; other GPU clients on the machine make single readings noisy)

RT compute pass, ms: Andes 20 km shadows 5.1, AO 1.6, reflections 0.2, all 10.5; Norway coast 150 m shadows 4.0, reflections 1.6, all 8.1; terminator over Himalaya from 900 km shadows 4.8, all 7.1; orbit disc 9000 km shadows 0.8, all 2.1. Raster only frame (wall, includes CPU): 4 to 14 ms. The sky/lighting pass itself rises about 0.2 to 1 ms with the extra loads. 720p numbers measured earlier are 0.8 to 4.8 ms for all effects.
Scaling with altitude: cost is per pixel covered by surface, so it falls from orbit (surface pixels are fewer, rays escape quickly, large coarse triangles) to the ground (every pixel, complex BVH traversal across 1.5 to 1.9 million triangles).
Acceleration structures (synthetic grid benchmark, `ARC_RT_BENCH=1 cargo test -p engine-render-wgpu --features raytracing --lib rt:: -- --nocapture`): 1024 BLAS of 2048 triangles build in 131 ms (about 0.13 ms each, 16 Mtri/s); 256 of 32768 in 46 ms (184 Mtri/s); TLAS build 1 to 2 ms for 1024 to 256 instances; about 150 bytes per triangle. The planet poses hold 1.5 to 1.9 million triangles in 1100 to 1400 BLASes (about 250 MB) and 600 to 770 instances.
TLAS is rebuilt every frame (camera-relative transforms change with the camera); BLASes are built once per mesh and kept.

## Review (images in scratchpad rt18, viewed)

Sheets: `sheet_terrain.png` (Himalaya 9 km, Alps 20 km, Andes 20 km, fjord 8 km at low sun; raster, ray traced, abs diff x4), `sheet_misc.png` (terminator over Himalaya from 900 km, Norway coast at 150 m, Bahamas at 300 m, Bahamas oblique from 400 km), `sheet_fjord_crops.png` (raster, shadows, AO, all).

- Better: shadows. Sun-lit snow and slopes behind nearer ridges now fall into shadow (Andes, Himalaya), valleys and fjord walls cast shadows onto slopes and water, and at the terminator over the Tibetan plateau ridges darken on their lee sides: real terrain self-shadowing the raster lighting cannot produce. Reflections: at 150 m the opposite shore and hills mirror into the ripples (broken by the wave normals), clearly better than the uniform sky reflection.
- Worse or noisy: in the fjord crop the shadows have blotchy, hard-edged patches on gentle slopes: self-shadowing and acne from the BLAS holding blend-0 (unmorphed) positions while the raster draws the geomorphed surface, and from coarse meshes; four samples per pixel with a fixed noise pattern give a grainy penumbra. A thin bright dashed line sits along the water edge of reflected shores (hit rejected at the waterline). Sky visibility (AO) is barely visible on this terrain (400 m rays, soft ambient), so low value for its cost. Bahamas shallows and the coast at 300 m showed almost no change: shadows and reflections are absent there (flat terrain, hazy low sun), so ray tracing does not help those.
- Needs: a denoiser (temporal accumulation with blue noise, or a spatial filter on the visibility texture), more precise BLAS (morphed vertices) and caster selection that does not require turning frustum culling off (the RT runs draw 900 cells instead of 250 to 700).

## Verification

fmt, clippy -D warnings (workspace, default features and with planetary-app/raytracing), tests of engine-render, engine-render-wgpu (also with `--features raytracing`: instanced quad ray queries, build cost and memory, backend shadow test, off equals raster), engine-sdk, planetary-app, `cargo test -p xtask --locked`, `cargo deny check`, check-deps, check-canary all pass. Exception: `planetary-app` `sdk_only` has two failures (`no_wall_clock_in_planetary_crates`, `wall_clock_only_in_telemetry_module`) that come from `Instant` already present in `tests/orbit_review.rs` on master (the `ARC_ORBIT_TIME` code), not from this spike.

## Recommendation

Limit: keep as an experimental feature, off by default; ray traced shadows are worth pursuing, AO is not, reflections are promising at low altitude. See ADR-0029 for the production list.
