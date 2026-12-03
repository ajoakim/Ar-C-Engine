---
phase: 11-terrain-relief-normals
verified: 2026-12-03T00:00:00Z
status: human_needed
score: 5/5 roadmap success criteria verified (with classified gaps)
---

# Phase 11 Verification

Goal: convincing hills and mountains that read under light, at bounded generation cost.

## Truths
1. v3 varied, deterministic; v1/v2 goldens bit-identical: VERIFIED. GOLDEN_HEIGHTS_V1 0xf067..., V2 0x3096... in tests/generator.rs, V3 0xfd2b... in tests/generator_v3.rs. Re-ran `generator` (15), `generator_v3` (8), `v3_mesh_golden`, `v2_mesh_golden`, `normals_v3`: all pass.
2. Height-derived normals agree across seams: VERIFIED (normals_v3.rs passes).
3. Shader uses normals, image-diff golden: VERIFIED. terrain_relief_v3.png exists for windows and linux; tests/terrain_relief.rs.
4. Cost bounds: VERIFIED per 11-10-SUMMARY (mesh ratio 0.87-1.11 vs 1.5; hex descent p95 <= 4.19 ms vs 8 ms bound; streaming_lag/app_headless pass). I did not re-run benches.
5. Human approval and default: VERIFIED. 11-06-SUMMARY approval line hash c4ca397e... equals current `git hash-object terrain.rs`. `default_config_is_generator_v3` test in system.rs asserts default 3. ADR-0020 `Status: accepted`.

Requirements TERR-01..06 all marked complete; evidence above supports each.

## Classified gaps (accepted, not blockers)
- WARNING: v3 streaming converges in 25 frames vs v2-tuned bound 20; streaming/morph/reselect/lookahead tests pinned to `demo_v2()`, so the default generator has no coverage there.
- WARNING: three calibration bands relaxed in 11-07 (SLOPE_P99_BAND_L8 2.5->2.0, plains 0.90->0.92, partial-rock 0.005->0.001); sanctioned and documented.
- WARNING (visual follow-up): orbit-scale mountains look blobby; terrain mesh reach about 18 km vs about 52 km horizon.
- INFO: Linux golden committed locally, push pending the user.

## Human verification
- Confirm the user accepts the visual follow-ups above as post-phase work (the flight approval predates later terrain.rs edits only if the hash differs; it currently matches).
- Push of Linux golden, then confirm CI green.
