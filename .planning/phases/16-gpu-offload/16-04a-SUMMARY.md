---
phase: 16-gpu-offload
plan: 04a
subsystem: render-telemetry
tags: [gpu-timing, ray-tracing, baseline, telemetry]
requires: []
provides:
  - "GpuPassTimings glare_ms, rt_ms, as_build_ms, denoise_ms and four appended perf CSV columns"
  - "RtScene::prepare(draws: &[&DrawCommand]) seam for 16-04d"
  - "RT review set, run commands and pre-16-04 baseline (target/rt-baseline/, untracked)"
affects: [16-04b, 16-04c, 16-04d, 16-04e]
key-files:
  modified:
    - crates/engine-render/src/backend.rs
    - crates/engine-render-wgpu/src/backend.rs
    - crates/engine-render-wgpu/src/post.rs
    - crates/engine-render-wgpu/src/rt/scene.rs
    - crates/engine-render-wgpu/src/rt/mod.rs
    - extensions/planetary/planetary-app/src/telemetry.rs
    - extensions/planetary/planetary-app/tests/telemetry.rs
    - extensions/planetary/planetary-app/tests/orbit_review.rs
key-decisions:
  - "One AS-build bracket around BLAS plus TLAS (not split), via empty compute passes with timestamp_writes"
  - "Telemetry changes no pixel: 18 of 18 PNGs byte-identical to master"
requirements-completed: [G-04]
completed: 2026-12-04
---

# Phase 16 Plan 04a: RT telemetry and baseline Summary

Per-pass GPU ms for the RT trace, glare, the acceleration-structure build (one span around BLAS plus TLAS) and the denoise pass now reach `GpuPassTimings` and the perf CSV, and a pre-16-04 baseline of the RT review set exists.

## Commits

- a69b9a0 feat(16-04a): timing fields, AS bracket, CSV columns, `prepare` seam
- c97d5de test(16-04a): orbit_review prints min GPU as_build/glare/rt/denoise, adds `ARC_ORBIT_FRAMES`

## Baseline provenance

- Master commit: `5f470eff6d6d396de9d1c78fcba4e9493e5740be` (clean source tree).
- Machine: Intel Arc B580, Vulkan, 1920x1080 (also for the square disc pose), `ARC_ORBIT_RT=all`, min over 15 frames, pack `C:/development/Ar-c_engine/target/earth/gebco-l6s`.
- Files (untracked, regenerate from the commit above if lost): `target/rt-baseline/{raster,rt,rt-cull,rt-repeat}/*.png`, logs `target/rt-baseline/{raster,rt,rt-cull,rt-repeat}.log`, after-change renders `target/rt-baseline/after-04a/{raster,rt}/`, replay CSVs `replay_rt_master.csv`, `replay_rt_04a.csv`.
- Noise floor: `rt/` and `rt-repeat/` (master vs master) are byte-identical for all 9 poses, so the RT render is deterministic and the floor is zero. Later plans must match byte for byte where they claim no pixel change.

## RT review set

```
RT_SET=rt_himalaya_lowsun,rt_alps_lowsun,rt_andes_lowsun,rt_fjord_8km,rt_terminator_himalaya,rt_coast_norway_150m,coast_bahamas,bahamas_oblique,orbit_disc_africa
mkdir -p C:/development/Ar-c_engine/target/rt-baseline/rt
CARGO_TARGET_DIR=C:/development/gate-target ARC_ORBIT_DIR=C:/development/Ar-c_engine/target/rt-baseline/rt \
ARC_ORBIT_SIZE=1920x1080 ARC_ORBIT_RT=all ARC_ORBIT_ONLY=$RT_SET ARC_ORBIT_PACK=C:/development/Ar-c_engine/target/earth/gebco-l6s \
cargo test --release -p planetary-app --features raytracing --test orbit_review orbit_review -- --ignored --nocapture --exact
```

Variants: `raster/` (no `ARC_ORBIT_RT`), `rt-cull/` (`ARC_ORBIT_RT=all ARC_ORBIT_RT_CULL=1`). Acne crops: `rt_fjord_8km`, `rt_himalaya_lowsun`. Moving reference: `flight.path` replay.

Replay command. IMPORTANT correction to the plan: the windowed example only opens the ray-tracing device when `ARC_RT=1` is set in the environment; without it `--rt all` silently runs raster (my first two replays did, and gave `gpu_rt_ms` 0). Use:

```
ARC_RT=1 CARGO_TARGET_DIR=C:/development/gate-target cargo run --release -p planetary-app --features raytracing --example planetary_flight -- --dataset C:/development/Ar-c_engine/target/earth/gebco-l6s --replay-path C:/development/Ar-c_engine/flight.path --replay-step 0.016667 --present-mode fifo --rt all --perf-log target/rt-baseline/replay_rt_master.csv
```

(`--perf-log` path is relative to the cwd of the run.) The master replay was taken from a detached worktree of `5f470ef` (removed afterwards); the CSV has no RT columns there.

## Per-pose baseline (master, min over 15 frames, ms)

Master sky_ms/clouds_ms/rt_ms are from the `post timings` line of `rt.log`; glare_ms is 0.000 in every pose (glare off in the harness). `blas_built` is 0 for every pose: the harness holds each pose until streaming settles, so these are steady-state numbers, not build-heavy frames. `as_build_ms` comes from the after-04a run (the field did not exist on master). Raster, rt and rt-cull drawn cells differ because RT turns frustum culling off; rt-cull is the case 16-04d fixes.

| pose | drawn cells raster / rt / rt-cull | blas_count | blas_built | instances | triangles_total | GPU bytes | rt_ms | sky_ms | clouds_ms | glare_ms | rt-cull: rt_ms / instances / tris | as_build_ms (after) |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| orbit_disc_africa | 685/685/685 | 1060 | 0 | 589 | 1459008 | 454255040 | 1.906 | 1.256 | 0.554 | 0.000 | 1.808 / 589 / 1459008 | 0.168 |
| bahamas_oblique | 368/898/368 | 1477 | 0 | 758 | 1980640 | 555584320 | 1.645 | 1.355 | 0.618 | 0.000 | 1.558 / 175 / 499136 | 0.103 |
| coast_bahamas | 900/898/900 | 1191 | 0 | 762 | 1559072 | 493715456 | 6.063 | 0.915 | 0.695 | 0.000 | 5.972 / 519 / 1365024 | 0.174 |
| rt_himalaya_lowsun | 898/900/898 | 1297 | 0 | 772 | 1679488 | 511045440 | 3.147 | 1.357 | 1.006 | 0.000 | 2.890 / 590 / 1455264 | 0.169 |
| rt_alps_lowsun | 811/900/811 | 1363 | 0 | 765 | 1799488 | 529107840 | 5.108 | 1.551 | 1.094 | 0.000 | 4.405 / 456 / 1255776 | 0.119 |
| rt_andes_lowsun | 758/900/758 | 1410 | 0 | 763 | 1858304 | 537532608 | 6.968 | 1.380 | 0.528 | 0.000 | 6.417 / 422 / 1181792 | 0.120 |
| rt_fjord_8km | 900/900/900 | 1297 | 0 | 752 | 1701600 | 514966848 | 5.305 | 1.238 | 1.582 | 0.000 | 5.459 / 549 / 1485376 | 0.122 |
| rt_terminator_himalaya | 425/746/425 | 1169 | 0 | 593 | 1582816 | 478637760 | 4.121 | 1.286 | 0.774 | 0.000 | 3.873 / 241 / 699072 | 0.102 |
| rt_coast_norway_150m | 900/900/900 | 1214 | 0 | 768 | 1586464 | 497740480 | 6.327 | 1.403 | 0.905 | 0.000 | 5.564 / 614 / 1494240 | 0.169 |

rt_ms run-to-run: the after-04a run reproduced master within 1 percent on seven poses, `rt_himalaya_lowsun` +5 percent (3.306 vs 3.147), and `orbit_disc_africa` 3.628 vs 1.906. The orbit disc rt_ms differs by almost 2x between two runs of identical code on the same machine, so treat that pose's rt_ms as unreliable (image identical). I did not investigate the cause.

## Replay (flight.path, 6297 frames, fifo, ARC_RT=1, ARC_RT all, first 10 frames skipped)

| | master | after 04a |
|---|---|---|
| gpu_frame_ms mean / p99 | 2.517 / 4.750 | 2.469 / 4.339 |
| gpu_total_ms mean / p99 | 2.636 / 3.683 | 2.524 / 3.263 |
| gpu_rt_ms mean / p99 / max | n/a | 1.361 / 2.046 / 2.358 |
| gpu_as_build_ms mean / p99 / max | n/a | 0.197 / 0.973 / 1.729 |
| gpu_glare_ms mean | n/a | 0.015 (non-zero on 1033 frames) |
| gpu_denoise_ms | n/a | 0 (no denoise pass yet) |

master frame_ms mean 16.67, p99 22.70 (vsynced at 60 Hz). A replay is real-time streaming, so its numbers carry run-to-run variance; I took one run each.

## Pixel identity

All 9 raster and all 9 RT PNGs from the after-04a runs are byte-identical to the master baseline (`cmp`). Telemetry changes no pixel.

## Observations from the "before" RT images (viewed)

- `rt_fjord_8km`: the view is mostly low cloud; the terrain shadow edges in the visible ridge are soft but blotchy, no clean shadow shape.
- `rt_himalaya_lowsun`: shadowed valleys show broad dark patches with ragged, banded edges on the nearer ridges; far snowy peaks are clean.
- `rt_coast_norway_150m`: the clearest defects: the water reflection of the far shoreline breaks into hard-edged horizontal dashes (no denoise), the far shoreline carries a dashed white line, and the near dark slope has a stair-stepped lower edge.

## Mid-morph pose (for 16-04e)

`rt_fjord_8km`. The pose harness does not print per-pose `morph_mean`; the replay CSV only gives the flight-wide value (0.000 to 0.755), so I could not verify that the fjord cells are mid-morph. 16-04e should measure the pose's morph share first (add a print of the terrain morph report to `orbit_review.rs`) and swap to the RT-set pose with the highest share of 0.2 < morph < 0.8 cells if the fjord is not mid-morph.

## Implementation notes

- Scene ring 4 to 6 stamps: 4/5 bracket `RtScene::prepare` with empty compute passes (`as-build-begin`, `as-build-end`), tag bit 2. Post ring 12 to 14: stamps 12/13 for denoise, tag bit 16, nothing writes them yet (reads 0).
- `GpuPassTimings::total_ms()` still sums only the six original passes, so `gpu_total_ms` keeps its meaning.
- CSV: `gpu_glare_ms,gpu_rt_ms,gpu_as_build_ms,gpu_denoise_ms` appended after `ds_missing_lookups`; `tests/telemetry.rs` pins the master header as a prefix.
- `RtScene::prepare` takes the filtered caster list; `casts` is now `pub(crate)` and the filter lives at the call site in `backend.rs`, instance order unchanged.
- `orbit_review.rs`: min of the four GPU fields printed on the `rt` line; `ARC_ORBIT_FRAMES=<n>` replaces the pose's minimum held frames.

## Deviations from Plan

**1. [Rule 3 - Blocking] Replay command lacked `ARC_RT=1`.** The windowed example only enables the RT device with that environment variable; the plan's command produced raster frames with `gpu_rt_ms` 0. Re-ran both replays with `ARC_RT=1` (the master one from a temporary detached worktree). The two earlier raster-with-flag CSVs are kept as `replay_raster_flag_{master,04a}.csv`.

**2. Both `orbit_review.rs` additions (Task 3 scope) were committed separately from Task 2**, as the plan splits them.

## Gates

fmt check, clippy (with and without `planetary-app/raytracing`), `cargo test -p engine-render -p engine-sdk`, `-p engine-render-wgpu` with and without `raytracing` all pass. NOT confirmed: the long tail (`cargo test -p planetary-app` with the two skips, xtask tests, `cargo deny check`, check-deps, check-canary) was still running when I stopped waiting (planetary-app's integration binaries take over 20 minutes). The telemetry test binary passed. Re-run these before relying on the plan as gated.

## Known Stubs

`denoise_ms` reads 0 until 16-04c adds the pass (by design, same convention as `cull_ms`).
