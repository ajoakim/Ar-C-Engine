---
phase: 12-lod-detail-transition
plan: 01
subsystem: planetary-app / planetary-dataset tests (measure only)
tags: [lod, appearance-handover, baseline, calibration, wave0]
requires: []
provides: [CPU appearance-handover metric (procedural v3 + dataset colour path), calibrated T, before-images, GPU baseline scores, Wave0 verdict]
affects: [12-02, 12-03, 12-04, 12-05, 12-06]
key-files:
  created:
    - extensions/planetary/planetary-app/tests/appearance_handover.rs
    - extensions/planetary/planetary-app/tests/appearance_series.rs
    - extensions/planetary/planetary-app/tests/support/parent_field.rs
    - extensions/planetary/planetary-dataset/tests/appearance_handover_colour.rs
  modified: []
requirements: [VIS-03]
completed: 2026-12-03
---

# Phase 12 Plan 01: Wave 0 appearance-handover baseline and threshold calibration

Measure-only: no file under crates/, any src/ or any .wgsl changed. The v1.0 behaviour (normal, rough and slope not blended) is recorded as the baseline on the v3 procedural descent (hex and cube) and on the dataset colour path (cube, Earth pack and synthetic fixture), and T is calibrated per term as `sqrt(B * R)`.

## Method

- Procedural (`appearance_handover.rs`): `TerrainParams::demo_v3()` pinned explicitly (hex default settings and `cube_default`), `settle_each_frame = true`, the morph_handover.rs slow approach (0.5 % altitude per frame from 1e6 m to 100 m, 1838 frames, same Frame/event detection). At every refine event with a drawn parent the child mesh and the gone parents' meshes are built with the topology's own `build_mesh`. For every child grid vertex (skirts removed by dropping non-surface-facing triangles) the "parent as drawn" normal is the parent mesh's own vertex normals interpolated barycentrically in the parent triangle containing the child direction (`support/parent_field.rs`); hex children are not nested, so vertices outside every gone parent are counted and skipped. Step = angle between the normal the child shows and the parent-as-drawn normal, at vertices and at child triangle centroids (linear interpolation of the shown normals).
- `blend_appearance` knob of the metric function only: false = v1.0 (child shows its own normal); true = `normalize(mix(own, target, m_child))` with `target` = the parent-as-drawn normal quantised to snorm16 exactly as plan 02 packs it (`round(x*32767)/32767`). The target is the parent mesh normal interpolated at the child vertex (the construction plan 04 ships); R therefore measures snorm16 quantisation plus the child-triangle-vs-parent-triangle interpolation mismatch.
- Colour path (`appearance_handover_colour.rs`): cube topology, 64 seeded directions x mesh levels, child cell plus its parent one level coarser. Terms: normal (deg), rough and slope bytes (slope by the uploader formula), colour bytes. Predicted rough target is the parent-level read `vertex_colour_lv(d, level - 1).rough` (point sample, as plan 05 specifies). Also the plan's dC: `|morph_land - vertex_colour_lv(d, level-1).land|`.
- Floors (plan): normal 0.5 deg, rough/slope 4 (of 255), colour 2 (of 255).

## Results

### Procedural v3 slow approach (baseline = v1.0, predicted = per-vertex normal target, degrees)

| | hex | cube |
|---|---|---|
| frames / refine events | 1838 / 1400 | 1838 / 1354 |
| grandparent (multi-level) arrivals, children counted by my detection | 5 | 24 |
| `multi_level_handovers` counter summed over frames (ancestors) | 2 | 5 |
| vertices measured (hex: outside every gone parent, skipped) | 787047 (496929 skipped) | 1463359 (11147 skipped) |
| baseline vertex max / p99 | 0.9552 / 0.0701 | 1.6515 / 0.0435 |
| baseline triangle-centroid max / p99 | 0.6377 / 0.0507 | 0.6829 / 0.0199 |
| predicted vertex max / p99 | 0.001485 / 0.001247 | 0.001480 / 0.001245 |
| predicted triangle max / p99 | 0.014957 / 0.001095 | 0.002009 / 0.001092 |
| **B** (baseline max) | **0.9552** | **1.6515** |
| **R** (predicted max) | **0.014957** | **0.002009** |
| B / R | 63.9 | 822 |
| baseline vertices above the 0.5 deg floor | 90 of 787047 | 88 of 1463359 |
| **T = sqrt(B R)** | **0.1195** | **0.0576** |

Single-level vs multi-level: grandparent arrivals are 0.4 % (hex) and 1.8 % (cube) of refine events on this slow approach; multi-level is rare when the descent is slow. The fast scripts were not measured here (they need a drawn parent too; plan 05 covers the coarse-fallback arrivals).

The shipped uv morph on the palette path leaves no step: uv step max 0.00000 (hex), 0.00056 (cube, p99 0).

Honest magnitude note: B exceeds the floor but only at ~0.01 % of vertices; the p99 of the baseline (0.04 to 0.07 deg) is far below visibility. On the procedural v3 planet the normal pop is real but rare and small; the procedural renders at 2 km and 300 m are near-featureless flat colour, so this planet is a poor place to see a handover.

### Dataset colour path (cube, 64 directions)

Earth pack `target/earth/gebco-l6s` (n = 16, levels 3..=10, 512 parent/child pairs, 142573 vertices; height max sample level 14, colour layer levels 8..14):

| term | baseline max / p99 | predicted max / p99 | floor | B/R |
|---|---|---|---|---|
| normal (deg) | 17.9034 / 2.6874 | 0.001463 / 0.001240 | 0.5 | 12234 |
| rough (byte) | 255 / 107 | 255 / 41.0 | 4 | 1.0 |
| slope (byte) | 71.0 / 9.0 | 33.5 / 2.0 | 4 | 2.1 |
| colour (byte), own land vs morph_land, both against the parent-as-drawn | 159.5 / 30.0 | 159.5 / 20.0 | 2 | 1.0 |

Plan dC (`morph_land` vs the parent-level land at the same direction): p99 0, but 65 of 142573 vertices (0.05 %, max 136; 11 on patch borders, 54 interior) differ by more than the floor. Not investigated (measure-only); isolated outliers, not a systematic term.

Synthetic-colour fixture (cube n = 8, levels 2..=8, 448 pairs, 33980 vertices; fixture heights max sample level 4, synthetic colour layer 3..5, level offset e = 3): normal baseline max 0.1643 deg (below floor), rough 0, slope 1 vs 2, colour 1.0 vs 1.0, plan dC 0. The fixture is too shallow to show a real level change; the pack is the colour-path evidence.

Reading of the colour path:
- Normal is clearly separable (17.9 deg vs 0.0015 deg): T = sqrt(17.9034 * 0.0015) = 0.164 deg.
- Rough and slope are NOT separable with the plan-05 target (point-sampled parent-level rough, slope of the target normal): the residual is the difference between a point sample at the child vertex and the parent mesh's value interpolated at that point (relief character is noisy between vertices). p99 improves (rough 107 to 41, slope 9 to 2) but the max does not (255 to 255, 71 to 33.5). No T for them. If a target taken from the interpolated parent mesh values (as for the normal) were shipped instead, the vertex residual is zero by construction; this is a design point for plan 04/05 to weigh, not decided here.
- The colour term already morphs (`morph_land`); the residual 20 bytes at p99 is the same point-sample-vs-interpolation effect and is identical before and after any normal/rough/slope fix.

### GPU frame series (appearance_series.rs, ignored, prints only)

Slow approach 20 km to 300 m, 838 frames, 1280x720, post and clouds off, Intel Arc B580 (Vulkan), descent target `lat 29.469 lon -139.441` (temperate inland low land found by the test; the default script target is open ocean and the first pass over it was featureless water). Pop score = max |second difference| over flagged frames / p95 over frames without a flagged neighbour:

| series | flagged frames | L | R | G | B | S |
|---|---|---|---|---|---|---|
| hex | 182 / 838 | 30.8 | 160.9 | 26.3 | 53.9 | 2.90 |
| cube | 168 / 838 | 36.3 | 123.9 | 30.5 | 47.0 | 5.35 |

These are the GPU baseline numbers for plan 06, with a stated limitation: the procedural plain at 300 m is a flat green field and the metric is dominated by horizon and sky-pixel changes (absolute second differences of order 1e-4 to 1e-3 of linear luminance), so it has low sensitivity to a terrain appearance step. Plan 06 should compare after against these numbers on the same target, and prefer the dataset Earth pose for visible detail.

### Before-images (outside git, inspected)

`C:/development/gate-target/phase12-review/before/` (pose `sahara_3km` heading 90/88, pitch -25, sun local; post, clouds off):
- `sahara_3km_proc_{20km,2km,0.3km}.png`: procedural v3 at lat 29.469 lon -139.441 (ARC_ORBIT_POSE `29.469,-139.441,<alt>,90,-25`). 20 km: smooth green-grey haze to the horizon; 2 km and 300 m: uniform olive field, no relief or texture visible. No handover pop can be seen in a still.
- `sahara_3km_earth_{20km,2km,0.3km}.png`: Earth pack at the pose's own place (Sahara): 20 km hazy sand with faint dune streaks, 2 km sand with blurry mottled relief, 300 m crisp dune ripples near the camera and softer detail toward the horizon. These show the blur-then-sharpen character a level change would swap between; no pop is visible in a single still.
- GPU series frames (every 10th and up to 60 flagged frames) in `series_hex/` and `series_cube/` next to it; late frames are flat green plain, no pop visible by eye.

No flight or visual verdict is claimed here; that is the user's.

## Calibrated thresholds in the committed tests

- `appearance_handover.rs`: `T_HEX_DEG = 0.1195` (B 0.9552, R 0.014957), `T_CUBE_DEG = 0.0576` (B 1.6515, R 0.002009); tests `baseline_exceeds_threshold_hex` and `_cube` assert `B > T` and `B >= 4R` on the baseline only.
- `appearance_handover_colour.rs`: `T_NORMAL_DEG = 0.164` (B 17.9034, R 0.0015), test `baseline_exceeds_threshold_colour_pack` (skips with a message when the pack is absent); `baseline_exceeds_threshold_colour_fixture` asserts only that the metric is not vacuous.
- No failing assertion is committed; the blended assertion belongs to plan 05.

## Deviations from Plan

1. [Rule 3 - blocking] The plan named separate `measure_*` printing tests and later `baseline_exceeds_threshold_*` asserting tests; each descent costs about 5 minutes in debug, so they are merged into one test per case (prints and asserts `B > T`).
2. [Rule 3] Added `tests/support/parent_field.rs` (not listed in files_modified) shared by both test crates through `#[path]`: the parent-as-drawn field (triangle location, barycentric interpolation). It is test code only.
3. [Rule 1] The first GPU series and before-images were taken over open ocean (the default script target and the pose's lat/lon on the procedural planet are water); they were discarded and redone on an inland low-land direction found by the test.
4. The plan's `dC` (`morph_land` vs parent-level land) was measured both as defined and as a stricter parent-mesh-interpolated comparison (rows above); the latter is an additional finding.
5. `cargo clippy --all-targets -D warnings` forced `as_chunks`/iterator forms in the helper; behaviour unchanged.

## Known Stubs

None.

## Blocking issues for plans 02 to 09

None blocking. Points the next plans should weigh:
- Rough and slope are not separable with a point-sampled parent-level rough target (B = R at max on the pack). Plan 05's pass criteria for those terms should not use a max-based B >= 4R test unless the target is changed to the parent mesh value interpolated at the child vertex (as the normal target is); only the normal has a calibrated T.
- The procedural v3 normal pop is rare and small (0.01 % of vertices above 0.5 deg, p99 < 0.1 deg) and the procedural ground is nearly flat colour; the visible effect, if any, is on the dataset path (normal up to 17.9 deg, p99 2.7 deg, rough p99 107/255).
- 65 isolated vertices on the pack have `morph_land` != parent-level land by more than the floor (max 136); cause not investigated.

## Self-Check: PASSED

Created files exist (3 test files, the support helper, this summary); fmt, clippy -D warnings and the two measuring test files pass; the commit touches no crates/, src/ or .wgsl path.

Wave0 verdict: A1 CONFIRMED | dominant: normal | colour: separable | T: normal_hex=0.1195,normal_cube=0.0576,colour_normal=0.164 | B: normal_hex=0.9552,normal_cube=1.6515,colour_normal=17.9034
