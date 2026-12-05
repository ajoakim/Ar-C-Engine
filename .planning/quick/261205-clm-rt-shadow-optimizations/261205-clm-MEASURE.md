# 261205-clm: RT shadow cost measurement

## Task 1 baseline (no code changes)

**HEAD:** 1b238db (`docs(261205-bic): summary and state row`), release build of that tree.
**Output:** `D:/arc-frames/clm/t1/` (PNGs, logs, CSVs, `progress.txt` with a process snapshot before every run).

### Machine state

- Wait: the 261205-bic planetary-app test run was still going at 09:17. The bounded poll saw no
  cargo, rustc or gate-target process after 483 s (09:25). No fallback was needed. bic then
  committed its SUMMARY (1b238db).
- Before each of the 19 timed runs the snapshot shows no foreign cargo, rustc or gate-target
  process.
- Desktop apps open during the runs (window titles): Firefox (Proxmox tab), Steam (webhelper),
  Windows Settings, Windows Terminal, the Warp terminal hosting the agent session. None of them was doing
  GPU work that I know of.
- Free space before the runs: C: 4.9 GB, D: 39 GB. Nothing was deleted.
- Python deviation: `python -I` hides user-site, where numpy and PIL live. The scratch script
  appends `site.getusersitepackages()` to `sys.path` and otherwise runs isolated.

### Noise floor (A)

`base_shadows` and `base_shadows_rep` are byte-identical on all four poses. A third run with the
same config (`spp4`, `ARC_ORBIT_RT_SAMPLES=4,8`) is byte-identical too. **Noise floor: 0 px.**

Timing spread over the three identical runs, per pose (max - min of gpu rt_ms): himalaya 0.004,
andes 0.032, terminator 0.008, coast 0.012 ms. The spread of the four-pose median is 0.006 ms.

Sahara flight.path frame 1500 at 1280x720, pixels differing from raster in any channel:

| run | > 10 | > 40 |
|-----|------|------|
| sahara_shadows | 8 | 0 |
| sahara_all | 8 | 0 |

This matches the 8 px that 16-04d measured.

### Per-effect split (B): 1920x1080, offscreen, min over 15 frames, no vsync

gpu ms per pose: as_build / rt (trace) / denoise.

| mode | himalaya_lowsun | coast_norway_150m | andes_lowsun | terminator_himalaya | median rt |
|------|-----------------|-------------------|--------------|---------------------|-----------|
| shadows | 0.159 / 1.457 / 0 | 0.170 / 1.833 / 0 | 0.119 / 5.107 / 0 | 0.101 / 2.460 / 0 | 2.147 |
| ao | 0.160 / 1.458 / 0 | 0.169 / 2.905 / 0 | 0.120 / 1.487 / 0 | 0.101 / 1.705 / 0 | 1.596 |
| reflections | 0.179 / 0.077 / 0 | 0.172 / 0.843 / 0 | 0.120 / 0.070 / 0 | 0.103 / 0.081 / 0 | 0.079 |
| all | 0.163 / 3.137 / 0 | 0.170 / 6.309 / 0 | 0.121 / 6.980 / 0 | 0.101 / 4.124 / 0 | 5.216 |

- The AS build is 0.10 to 0.18 ms whatever the effect, and the trace dominates.
- **Moon:** the harness does not report whether the moon is up (RtStats has no moon field and the
  log prints no moon state). The pose suns are `local:6,70`, `local:14,200`, `local:7,5` and
  `subsolar:10,-5`. The moon's `samples/2` share cannot be split out from these numbers.
- **"Only shadows cost" is only partly true offscreen.** AO costs about as much as shadows per pose
  (median 1.60 vs 2.15 ms) and is the larger one at the coast pose. Reflections are cheap except
  where there is water (coast 0.84 ms). The user's observation is about the replay, where
  `shadows` alone costs 0.67 ms of trace and `all` 1.47 ms (F below).

### Rays per pixel (C): shadows, `ARC_ORBIT_RT_SAMPLES=n,8`

| sun rays (moon rays) | himalaya | coast | andes | terminator | median rt | vs 4 |
|----------------------|----------|-------|-------|------------|-----------|------|
| 1 (1) | 0.437 | 0.546 | 1.402 | 0.730 | 0.638 | 0.30 |
| 2 (1) | 0.787 | 0.982 | 2.655 | 1.317 | 1.149 | 0.54 |
| 4 (2) | 1.457 | 1.845 | 5.075 | 2.456 | 2.151 | 1.00 |

**The inference holds: scaling is near-linear.** Going from 1 to 2 to 4 rays roughly doubles rt_ms
at each step, with a small fixed part (about 0.1 ms, from the 1-ray intercept). The trace is bound by
rays per pixel.

### Resolution (D): shadows at 960x540

Median rt 0.928 ms (himalaya 1.032, coast 0.704, andes 1.268, terminator 0.824) against 2.147 ms
at 1080p. The ratio (0.43, not 0.25) shows a per-pixel fixed cost plus the traversal of
distant geometry that does not shrink with pixel count.

- Projected C1 saving: 2.147 - 0.928 - 0.1 (upsample) = **1.12 ms (52 %)**.
- The half pass reads full-resolution depth and g-buffer for its source pixels, so the real figure
  will be somewhat lower.

### Denoise (E)

| mode | median rt | median denoise | median rt + denoise | vs shadows |
|------|-----------|----------------|---------------------|------------|
| shadows | 2.147 | 0 | 2.147 | - |
| shadows,denoise | 2.163 | 0.44 | 2.646 | +0.50 ms |
| shadows,denoise, 1 ray | 0.681 | 0.47 | 1.188 | -0.96 ms |

The denoiser costs about 0.4 to 0.5 ms at 1080p. One ray plus denoise is still about 1 ms cheaper than four rays.

### Windowed replay (F): flight.path, `--present-mode fifo`, `ARC_RT=1`, back to back

mean / p99 / max, first 10 frames skipped.

| run | frames | frame_ms | gpu_rt_ms | gpu_as_build_ms | gpu_denoise_ms | gpu_total_ms |
|-----|--------|----------|-----------|-----------------|----------------|--------------|
| A1 `shadows` | 6127 | 16.670 / 22.30 / 26.12 | 0.671 / 0.979 / 1.089 | 0.237 / 1.153 / 2.139 | 0 | 3.296 / 4.100 / 4.708 |
| B `shadows,denoise` | 6287 | 16.669 / 24.07 / 33.87 | 0.681 / 2.171 / 3.015 | 0.209 / 0.516 / 2.314 | 0.295 / 1.683 / 3.470 | 3.179 / 4.838 / 6.777 |
| A2 `shadows` | 6287 | 16.670 / 22.61 / 28.53 | 0.664 / 1.028 / 1.090 | 0.240 / 1.134 / 2.250 | 0 | 3.266 / 4.195 / 4.607 |
| `all` | 6287 | 16.670 / 22.30 / 30.50 | 1.474 / 2.197 / 2.454 | 0.201 / 0.906 / 2.347 | 0 | 2.798 / 3.488 / 3.860 |

- All four runs are vsync-locked (frame_ms mean 16.67 +- 0.1).
- **Spread between the two A runs:** gpu_rt_ms mean 0.007 ms, p99 0.05 ms.
- **16-04c's "trace 4x slower with denoise":** the mean is not reproduced (0.681 vs 0.67 ms). The
  tail is real: p99 2.17 vs about 1.0 ms and max 3.0 vs 1.09 ms. That makes it a tail effect,
  not a 4x mean. A likely cause is the denoiser's temporal history change interacting with the trace
  on some frames. I did not investigate further.
- The replay costs much less than the poses: the shadows trace is 0.67 ms at the window size
  against 2.15 ms on the 1080p poses. The 10 % share of the replay trace is 0.067 ms, so in
  the replay the 0.2 ms floor of the rule is what binds.

### C2 / C4 reading (G)

`cs_trace` already skips the following, and in each case vis stays 1.0:

- sky pixels (`depth > 0.0` fails)
- non-lit g-buffer (`g.w <= 0.5`)
- sun rays when `dot(n, sun) <= 0`
- moon rays when the moon is down (`m0.w <= 0`) or `dot(n, md) <= 0`

Night-side terrain has N.L <= 0 except near the terminator, where the rays are needed. The only new
C2 part is a per-pixel distance cap. C4 needs caster height (planet data), so in core it reduces
to the same cap and is folded into C2.

### Gate baseline (H), HEAD 1b238db

`cargo test -p xtask --locked`, `cargo test -p engine-render-wgpu --features raytracing` and
`cargo test -p engine-render-wgpu` all pass, with no failures. Logs are `D:/arc-frames/clm/t1/gate_*.log`.

### Drop rule

An option ships only if both hold:

- Its net saving on the four poses at 1080p is **>= 0.2 ms OR >= 10 % of gpu_rt_ms**. Net saving
  is the median over poses of (rt_ms + denoise_ms + any new pass) against `base_shadows`.
- The saving is **larger than the run-to-run spread**: 0.032 ms worst per-pose pose spread, 0.007 ms
  replay A-spread.

Every shipped option must also keep Sahara frame 1500 at no more than 8 px over 10 against raster
(noise floor 0).

### Decisions

- **C1 (shadow_half): BUILD.** The 540p bound projects 1.12 ms (52 %) net, far above 0.2 ms.
- **C2 (shadow_km distance cap): BUILD.** It is always built. Its saving is pose-dependent and can only be
  judged after implementation (Task 4).
- **C3 (shadow_rays): BUILD.** 1 ray saves 1.51 ms (70 %) and 2 rays save 1.00 ms (46 %) of median
  rt. With denoise, 1 ray still nets -0.96 ms.
- **C4: folded into C2** (see G).

Viewed images, `D:/arc-frames/clm/t1/crops_spp1/` (base | 1 ray | amplified diff):

- **Andes:** with one ray the soft penumbra gradient at shadow edges is gone. Edges become hard and
  slightly more stair-stepped. 1772 px differ by more than 8 (3 % of the RT-affected pixels).
- **Terminator:** a few bright peaks near the terminator band get blockier edges. 178 px differ.
- **Coast:** 39 px, invisible.

## Task 4: built options, measured (HEAD 4926184, release)

**Output:** `D:/arc-frames/clm/t4/` (renders, logs, CSVs, crops, `progress.txt`).

**Machine:** before Task 4 a short foreign `cargo` and `planetary_flight` run was seen at 10:01. It had exited by 10:02, before the batch started. The batch snapshots show no cargo, rustc or gate-target process before any of the 24 offscreen runs or the 12 replays. The desktop apps were the same as in Task 1. The replay tails were heavier than in Task 1 (p99 2 to 3 ms against 1 ms) for reasons I could not identify, so I re-ran the most variable triple (km100) once.

No-token identity: byte-identical

That covers `shadows`, `all` and raster on the four poses against `t1/base_shadows`, `t1/base_all` and `t1/raster`, and Sahara `shadows`, `all` and raster against `t1/sahara_*`. All 15 files are byte-identical. The shader refactor (the shared `shadow_rays` fn) did not change the default output.

### Pose timings, 1920x1080 (gpu min over 15 frames; rt / denoise ms)

| setting | himalaya | coast | andes | terminator | median rt+dn | saving vs base | % |
|---------|----------|-------|-------|------------|--------------|----------------|---|
| base `shadows` | 1.462 | 1.843 | 5.085 | 2.590 | 2.216 | - | - |
| `shadow_km=10` | 0.071 | 1.785 | 0.073 | 0.077 | 0.075 | 2.14 | 97 |
| `shadow_km=30` | 0.761 | 2.088 | 0.073 | 0.086 | 0.423 | 1.79 | 81 |
| `shadow_km=100` | 1.341 | 1.907 | 3.913 | 0.306 | 1.624 | 0.59 | 27 |
| `shadow_rays=1` | 0.437 | 0.549 | 1.397 | 0.728 | 0.639 | 1.58 | 71 |
| `shadow_rays=2` | 0.885 | 0.983 | 2.661 | 1.319 | 1.151 | 1.07 | 48 |
| `shadow_rays=1,denoise` | 0.439/0.394 | 0.553/0.496 | 1.400/0.406 | 1.322/0.824 | 1.427 | 0.79 | 36 |
| `shadow_rays=2,denoise` | 0.789/0.395 | 0.999/0.497 | 2.656/0.407 | 1.694/0.593 | 1.891 | 0.33 | 15 |
| `shadow_half` | 0.530 | 0.630 | 1.431 | 0.802 | 0.716 | 1.50 | 68 |
| `shadow_half,denoise` | 0.537/0.391 | 0.639/0.494 | 1.444/0.403 | 0.810/0.468 | 1.206 | 1.01 | 46 |
| `shadow_half,shadow_rays=2` | 0.345 | 0.405 | 0.818 | 0.781 | 0.593 | 1.62 | 73 |

- `shadow_half` rt_ms includes the half pass, because the timestamps bracket both dispatches.
- The AS build is unchanged by every option (0.10 to 0.19 ms, with one 0.38 outlier on terminator/km100).
- **Pose spread:** base terminator moved from 2.46 (Task 1) to 2.59 ms. The worst per-pose spread across Task 1 and Task 4 bases is 0.13 ms. The terminator readings of the denoise runs are also noisier (rays1_dn terminator rt 1.32 against 0.73 without denoise).
- Every saving above is larger than 0.13 ms.
- **coast_norway_150m:** with any cap, its shadows are all near and the cap saves nothing there (1.79 to 2.09 ms against 1.84). Its cost is AO-like near-field rays.
- **terminator_himalaya:** at 900 km altitude, every cap removes all of its shadows.

### Replay A/B/A (flight.path, fifo, `ARC_RT=1`), mean / p99 / max

All runs are vsync-locked (frame_ms mean 16.669 to 16.721, inside 16.67 +- 0.1).

| triple | A1 gpu_rt_ms | B gpu_rt_ms | A2 gpu_rt_ms | A spread | B saving vs mean(A) | frame_ms A1 / B / A2 |
|--------|--------------|-------------|--------------|----------|---------------------|----------------------|
| `shadow_km=100` (1st) | 0.564 / 1.913 / 2.968 | 0.545 / 1.392 / 1.621 | 0.734 / 1.417 / 2.401 | 0.170 | 0.104 (16 %) | 16.689 / 16.670 / 16.669 |
| `shadow_km=100` (re-run) | 0.681 / 1.158 / 1.359 | 0.557 / 1.053 / 1.442 | 0.802 / 1.238 / 1.391 | 0.121 | 0.185 (25 %) | 16.669 / 16.670 / 16.698 |
| `shadow_rays=2` | 0.737 / 1.427 / 1.689 | 0.443 / 0.832 / 1.997 | 0.760 / 2.632 / 5.293 | 0.023 | 0.306 (41 %) | 16.721 / 16.669 / 16.669 |
| `shadow_half` | 0.789 / 2.979 / 6.006 | 0.363 / 0.921 / 3.864 | 0.829 / 3.266 / 6.511 | 0.040 | 0.446 (55 %) | 16.670 / 16.694 / 16.673 |

- gpu_denoise_ms is 0 in all of these runs.
- gpu_as_build_ms means are 0.17 to 0.32 ms in every run, with no option effect.
- `shadow_km=100` in the replay: the first triple's saving (0.10) is smaller than its A spread (0.17). The re-run's saving (0.185, 25 %) is larger than its spread (0.12) but under 0.2 ms. The replay evidence for the cap is weak.
- The written drop rule is judged on the four poses, where the cap saves 0.59 ms (27 %), well above the spread. So the cap ships, with this caveat recorded.

### Image comparison (px differing > 8 from base_shadows; share of the RT-affected px)

RT-affected is base vs raster > 8. Per pose: andes 52804, coast 139694, himalaya 46468, terminator 2142 px.

| setting | andes | coast | himalaya | terminator |
|---------|-------|-------|----------|------------|
| `shadow_km=10` | 28863 (52.4 %) | 26 (0.01 %) | 34899 (70.9 %) | 2131 (99.5 %) |
| `shadow_km=30` | 28863 (52.4 %) | 0 | 14447 (26.6 %) | 2131 (99.5 %) |
| `shadow_km=100` | 10409 (18.5 %) | 0 | 1816 (2.9 %) | 2131 (99.5 %) |
| `shadow_rays=1` | 1772 (3.0 %) | 39 (0 %) | 764 (1.2 %) | 178 (7.0 %) |
| `shadow_rays=2` | 1291 (2.1 %) | 0 | 348 (0.6 %) | 91 (3.8 %) |
| `shadow_rays=1,denoise` | 976 (1.7 %) | 0 | 230 (0.4 %) | 60 (2.3 %) |
| `shadow_rays=2,denoise` | 655 (1.2 %) | 0 | 185 (0.4 %) | 45 (1.8 %) |
| `shadow_half` | 7664 (9.2 %) | 19 (0.01 %) | 1816 (2.6 %) | 1051 (26.0 %) |
| `shadow_half,denoise` | 9154 (12.9 %) | 16 (0.01 %) | 1900 (3.1 %) | 1127 (39.8 %) |
| `shadow_half,shadow_rays=2` | 7936 (9.6 %) | 19 (0.01 %) | 1962 (2.9 %) | 1084 (27.6 %) |

**Sahara flight.path frame 1500** (1280x720), px differing from raster:

| run | > 10 | > 40 |
|-----|------|------|
| `shadows` (base) | 8 | 0 |
| `shadow_km=10` | 0 | 0 |
| `shadow_km=30` | 0 | 0 |
| `shadow_km=100` | 7 | 0 |
| `shadow_rays=1` | 8 | 0 |
| `shadow_rays=2` | 8 | 0 |
| `shadow_half` | 7 | 0 |
| `shadow_half,denoise` | 2 | 0 |
| `shadow_half,shadow_rays=2` | 7 | 0 |

None exceeds the base 8 px (noise floor 0), so the 16-04d blotch fix holds for every option.

### Viewed crops (base | option | amplified diff)

Crops are in `D:/arc-frames/clm/t4/crops_<option>/`, with zooms `zoom_half_andes.png` and `zoom_km100_andes.png`. I viewed them with the Read tool:

- **`shadow_rays=2`** (andes): the shadow shapes are unchanged. The diff is isolated single pixels along shadow edges, where the penumbra has two levels instead of four. It is hard to see at 1:1.
- **`shadow_rays=1`** (andes, terminator, Task 1 crops): the penumbra gradient is gone, so edges become hard and slightly more stair-stepped. On the terminator, a few bright peaks get blockier edges.
- **`shadow_half`** (andes, himalaya, terminator; zoom on andes):
  - Shadow edges keep their position. I saw no systematic half-pixel shift: the edge lines in the diff sit on both sides of the edges.
  - The stair steps along edges become 2 px instead of 1 px, which is visibly coarser at 5x zoom and faintly visible at 1:1 on long diagonal edges.
  - On the terminator pose, small dark speckles in the shadowed band change shape (26 % of its few RT pixels).
  - I saw no halos across depth edges.
- **`shadow_half,denoise`** (andes): the edges are slightly softer than base (spatial filter), with the same 2 px structure underneath.
- **`shadow_km=100`** (andes, himalaya, terminator; zoom on andes):
  - Beyond 100 km, valley and lee-slope shadows vanish and the far slopes look flatly lit. In the andes zoom, a large lee shadow on a far snow face is gone.
  - I saw no hard straight line at the cap distance. The cut follows terrain at constant camera distance, and where a shadow crosses it, it shows as a shadow that ends early, not as a seam across the image.
  - I added no fade band. Measure-first: no seam was visible, and a fade would trace the band anyway.
  - On the terminator pose (900 km up), all of the low-sun relief shadows disappear.
- **`shadow_km=30`** (himalaya): the shadows on the middle-distance ranges are gone. The mountains read much flatter. This is a clear visual cost.
- **Sahara frame 1500** (`shadow_half`, `shadow_km=100`, `shadow_rays=2`): no visible change. At most 96 px differ by more than 0, max 20 levels, on the haze layer at the right edge.

### Verdicts

(The `shadow_half` numbers and descriptions above are superseded by "Task 4b" below: that build had a
saturating distance channel.)

All three shipped options save far more than 0.2 ms and 10 % on the poses, and more than the pose spread. Sahara does not regress. Their visual costs are listed above. They ship as opt-in, as the plan specifies.

Verdict shadow_km: SHIP
Verdict shadow_rays: SHIP
Verdict shadow_half: SHIP

- **`shadow_km`:** the replay saving is weak (0.10 to 0.19 ms, close to the A spread). The cap pays at high and low-sun poses and does nothing for near-field shadows.
- **Menu values:** the measured values 10, 30 and 100 km stay as the menu choices.
- **Combination:** `shadow_half,shadow_rays=2` was the cheapest at 0.593 ms median (73 % saved), with the same image cost as `shadow_half`. In the replay, `shadow_half` alone saves the most, 0.45 ms (55 %).

## Task 4b: `shadow_half` fix and re-measurement (HEAD 354f86a)

**Output:** `D:/arc-frames/clm/t4b/`.

**Bug, found in review after Task 4.** The half texture was `rgba16float`, and its z channel holds the view
distance in metres. A half float saturates at 65504, so for every pixel beyond about 65 km all four depth
weights underflowed. The upsample then fell back to the first texel, which is 2x2 block replication. The
Task 3 GPU test could not see it: its strip edge happens to lie on a block boundary, so the replicated
value equalled the full-resolution one. That is why Task 4 showed "2 px stair steps".

**Fix (354f86a):**
- The texture is now `rgba32float` (8 MB at 1080p instead of 4 MB).
- With working depth weights, the plan's sigma (2 % of the distance) let the lit plate 300 km in front
  (5 %) bleed 12 luma into the shadow behind it, over the 8-luma test limit. Sigma is now 0.5 % of the
  distance. The plan says to fix the weights, not the assert.
- The GPU test now also requires interpolated odd columns.

**No-token identity (re-checked on 354f86a):** byte-identical. That covers `shadows`, `all` and raster on
the four poses, and Sahara `shadows`, `all` and raster, against Task 1.

**Machine:** foreign `cargo`/`rustc` processes appeared intermittently during this batch:
- before `base_all` (11:06)
- before `sah_half_dn` and `sah_half_rays2`
- before the first half replay triple

The affected runs:
- `base_all` and the Sahara runs are images only, so the load does not matter for them.
- The first half triple had an A spread of 0.24 ms, so I discarded it and re-ran it at 11:24 with no
  foreign process in the snapshots.

Pose timings, 1920x1080, rt / denoise ms:

| setting | himalaya | coast | andes | terminator | median rt+dn | saving vs base | % |
|---------|----------|-------|-------|------------|--------------|----------------|---|
| base `shadows` | 1.459 | 1.835 | 5.089 | 2.451 | 2.143 | - | - |
| `shadow_half` | 0.761 | 0.638 | 1.444 | 0.803 | 0.782 | 1.36 | 64 |
| `shadow_half,denoise` | 0.564/0.405 | 0.645/0.494 | 1.954/0.533 | 0.818/0.468 | 1.212 | 0.93 | 43 |
| `shadow_half,shadow_rays=2` | 0.349 | 0.412 | 0.824 | 0.505 | 0.459 | 1.68 | 79 |

The f32 texture costs about nothing against Task 4: andes 1.444 against 1.431, coast 0.638 against 0.630.

Replay A/B/A (idle re-run, mean / p99 / max). The B saving is 0.364 ms (51 %) and the A spread is 0.012 ms.

| run | frame_ms mean | gpu_rt_ms |
|-----|---------------|-----------|
| A1 `shadows` | 16.673 | 0.714 / 1.257 / 2.647 |
| B `shadows,shadow_half` | 16.705 | 0.356 / 0.729 / 5.928 |
| A2 `shadows` | 16.668 | 0.726 / 1.749 / 9.746 |

**Default-cost check.** The Task 4 and 4b `shadows` A legs (0.56 to 0.83 ms) ran above Task 1's 0.664 to
0.671 ms. To tell code from machine, I built HEAD 1b238db (Task 1) in a worktree on D: and ran old / new
/ old / new back to back, `--rt shadows`:

| binary | run 1 gpu_rt_ms mean | run 2 gpu_rt_ms mean | frame_ms |
|--------|----------------------|----------------------|----------|
| old (1b238db) | 0.684 | 0.771 | 16.695 / 16.688 |
| new (354f86a) | 0.712 | 0.695 | 16.668 / 16.671 |

New (mean 0.704) sits inside old's spread (mean 0.728), so the default path has no regression. The machine
simply ran the replay slower than in Task 1, for both binaries.

Pixels differing by more than 8 from base (share of the RT-affected pixels):

| setting | andes | coast | himalaya | terminator |
|---------|-------|-------|----------|------------|
| `shadow_half` | 8533 (10.5 %) | 20 | 1629 (2.3 %) | 1358 (29.9 %) |
| `shadow_half,denoise` | 8278 (12.5 %) | 17 | 1470 (2.3 %) | 1072 (40.8 %) |
| `shadow_half,shadow_rays=2` | 8938 (11.0 %) | 20 | 1783 (2.5 %) | 1392 (30.9 %) |

Sahara frame 1500, pixels differing from raster:

| run | > 10 | > 40 |
|-----|------|------|
| `shadow_half` | 3 | 0 |
| `shadow_half,denoise` | 1 | 0 |
| `shadow_half,shadow_rays=2` | 3 | 0 |

The base is 8 px, so there is no regression.

Viewed: `crops_half/` (all four poses), `crops_sah_half/` and `zoom_half_andes.png` (base | fixed |
the Task 4 block version):

- **Edges:** shadow edges now blend over one pixel instead of showing 2 px blocks. They are slightly softer
  than full resolution, and the 1 px stair steps of the base become soft intermediate steps.
- **Shape:** I saw no edge shift. Shapes match the base.
- **Terminator:** the small dark speckles in the shadowed band are softened. In the diff they show as
  rings around each speckle.
- **Coast:** 2 isolated pixels differ.
- **Sahara:** no visible change.
- **Halos:** none seen at depth edges (ridges against far terrain).
- Not viewed: the look under camera motion, which needs a windowed run.

Also viewed after Task 4 (they had been listed but not read):
- `crops_rays2/` himalaya and terminator: isolated edge pixels, not visible at 1:1.
- `crops_km100/` coast: identical.
- `crops_sah_km100`: a faint diff on the haze at the right edge, max 12 levels.
- `crops_sah_rays2`: no diff.

Verdict for `shadow_half` after the fix:
- It saves 1.36 ms (64 %) on the poses and 0.36 ms (51 %) in the replay.
- Both savings exceed the spread, and Sahara does not regress.
- It stays **SHIP** (the verdict line above stands).
