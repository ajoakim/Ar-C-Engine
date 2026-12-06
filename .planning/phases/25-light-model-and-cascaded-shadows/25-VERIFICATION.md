# Phase 25 verification

| Req | Status | Evidence |
|---|---|---|
| LIGHT-01 | verified | engine-render `light.rs` tests; engine-sdk headless_lit `lights` module; extraction carries no GPU types (check-deps) |
| LIGHT-02 | verified | lights_gpu parity vs CPU twin (0.51/255); frame_baseline hashes and image_diff goldens unchanged with one sun |
| SHAD-01 | verified | `shadow-cascades` graph pass with flag and GPU timing (frame_graph test, gpu_shadows pass times) |
| SHAD-02 | verified with note | cascade math unit tests and deterministic LCG sweeps (proptest is not a workspace dependency) |
| SHAD-03 | verified | no-acne tests (0 differing channels steep/grazing), PNGs far_on, near_on, cascades_tint viewed, no seam across a split |
| SHAD-04 | verified with note | settings in `ShadowSettings`; shadows from a 10 cm prop to an 80 m by 200 m wall; per-pass cost reported. Not tried: structures beyond ~200 m |
| SHAD-05 | verified | contact_on vs contact_off PNGs viewed; luma 87 vs 153 at the base, no change when off |
| SHAD-06 | verified | planet_shadows.rs (93589 channels differ near ground, identical at 20 km), unit tests of `shadow_settings_for_altitude`, planet_near_on.png viewed; no planet types in engine-render |

Gate: fmt, clippy -D warnings, check-deps, xtask tests clean; workspace tests see the notes in
the final report. GPU tests skip on software and paravirtual adapters; image_diff (WARP) passes.

Limits: sun only casts; no per-cascade culling; atmosphere path scales albedo; both cascade taps
are always evaluated (cost); not run on macOS Paravirtual or Linux here.
