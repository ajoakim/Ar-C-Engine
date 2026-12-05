---
phase: quick-261205-clm
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - .planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md
  - crates/engine-render/src/post.rs
  - crates/engine-render-wgpu/src/post.rs
  - crates/engine-render-wgpu/src/rt/trace.rs
  - crates/engine-render-wgpu/src/shaders/rt.wgsl
  - crates/engine-render-wgpu/tests/rt_gpu.rs
  - extensions/planetary/planetary-app/src/user_settings.rs
  - extensions/planetary/planetary-app/src/settings_menu.rs
  - docs/sdk-usage.md
  - docs/limitations.md
  - docs/architecture/adr/0029-experimental-ray-tracing.md
  - .planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-SUMMARY.md
autonomous: true
requirements: [QUICK-261205-clm]

must_haves:
  truths:
    - "Per-pass GPU cost (AS build, trace, denoise) is measured on the review poses and on the flight.path replay before any code changes, and those numbers decide which candidates are built."
    - "Every shipped option is an opt-in token on the RT mode string; with no new token the RT output is byte-identical to the Task 1 HEAD baseline, and raster output with RT off stays byte-identical (existing goldens)."
    - "Every shipped option saves at least 0.2 ms or at least 10 percent of gpu_rt_ms at 1080p (net of any added pass and of gpu_denoise_ms). The saving must be larger than the A/B/A run spread. Options that miss this are removed from the code and listed in the SUMMARY with their numbers."
    - "For every shipped option there are image diffs against the baseline on rt_himalaya_lowsun, rt_coast_norway_150m, rt_andes_lowsun, rt_terminator_himalaya and Sahara flight.path frame 1500, with pixel counts reported and the PNGs viewed by the executor. Sahara frame 1500 does not regress against raster (16-04d measured 8 px over 10 luma)."
    - "The F1 menu offers the shipped RT shadow options, greyed out without the RT device. The settings file accepts their tokens (rt_tokens_valid), and a menu edit keeps them (rt_token round-trips)."
  artifacts:
    - path: ".planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md"
      provides: "per-pass baseline, probes, build/skip decision per candidate"
      contains: "gpu_rt_ms"
    - path: "crates/engine-render/src/post.rs"
      provides: "RayTracingSettings fields and from_mode tokens for the shipped options"
      contains: "fn from_mode"
    - path: "crates/engine-render-wgpu/src/shaders/rt.wgsl"
      provides: "the shipped shader paths, all behind uniform flags that are zero by default"
  key_links:
    - from: "RayTracingSettings::from_mode"
      to: "PostUniform r1.x / r2.yzw"
      via: "PostUniform::from_settings packs the new fields; zero means current behaviour"
      pattern: "u\\.r2\\["
    - from: "settings_menu.rs rt_token"
      to: "user_settings.rs rt_tokens_valid"
      via: "tokens written by the menu must validate when the file is read back"
      pattern: "rt_tokens_valid"
---

<objective>
Make the experimental ray-traced shadows cheaper without changing how they look by default. The user likes the look of the RT shadows. RT shadows are the only RT effect that visibly costs frame rate (AO and reflections do not).

Method: measure first, then build only the candidates the measurements support, each as an opt-in token on the `--rt` mode string. Re-measure each one and drop any that does not pay. Last, expose the survivors in the F1 menu and the settings file.

Candidates (from the user request):
- **C1** trace shadows at half resolution, with a depth/normal-aware upsample.
- **C2** skip rays that cannot be shadowed.
- **C3** fewer shadow rays per pixel, optionally with `denoise`.
- **C4** skip far pixels whose shadow is sub-pixel.

`--rt-casters` stays the recommended CPU-side saving and is not changed.

Output: MEASURE.md (the decisions), the shipped tokens with tests, image and timing evidence, the F1 menu and file tokens, docs, and the SUMMARY.
</objective>

<execution_context>
@$HOME/.claude/get-shit-done/workflows/execute-plan.md
@$HOME/.claude/get-shit-done/templates/summary.md
</execution_context>

<context>
@./CLAUDE.md
@.planning/phases/16-gpu-offload/16-04a-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04c-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04d-SUMMARY.md
@.planning/phases/16-gpu-offload/16-04e-SUMMARY.md
@docs/architecture/adr/0029-experimental-ray-tracing.md
@crates/engine-render-wgpu/src/shaders/rt.wgsl
@crates/engine-render-wgpu/src/rt/trace.rs

Rules for the executor:
- Set `CARGO_TARGET_DIR=C:/development/gate-target` on every cargo call.
- Never run `cargo bench --benches`. No push. No `unsafe`.
- Never name the reference game of local-research/.
- Engine core stays planet-agnostic: every new field is a generic pixel or metre quantity in `engine-render` / `engine-render-wgpu`, and every GPU path defaults off.
- C: has little free space, so all renders, CSVs and logs go under `D:/arc-frames/clm/`.
- Run the 20+ minute planetary-app integration suite at most once: in the background, log on D:.
- Commit trailer: `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Windowed replay needs the RT device env: `$env:ARC_RT=1` in PowerShell, `ARC_RT=1 ...` in bash. Without it, `--rt` silently runs raster (16-04a deviation 1).

Measurement validity (from 16-04e):
- The same binary gives `gpu_rt_ms` 1.4 ms when vsync-locked, but 2.6 to 8.75 ms when the frame cadence falls off 60 Hz.
- A replay CSV counts only if its frame_ms mean is 16.67 +- 0.1. Otherwise discard it and re-run.
- Always report frame_ms next to gpu_rt_ms.
- Replay A/B comparisons are A/B/A, back to back. Report the spread of the two A runs.
- Pose numbers come from the offscreen harness (min over 15 frames, no vsync). Take them with the machine otherwise idle.

<interfaces>
Current state, read from the code. The executor does not need to explore further.

crates/engine-render/src/post.rs:
```rust
pub struct RayTracingSettings { pub shadows: bool, pub ambient_occlusion: bool, pub reflections: bool,
  pub shadow_samples: u32 /*1..=16, default 4*/, pub ao_samples: u32, pub ao_radius_m: f32, pub frame: u32,
  pub denoise: bool, pub morph_blas: bool }
impl RayTracingSettings { pub fn all() -> Self; pub fn from_mode(text: &str) -> Option<Self> /* exact-match tokens, unknown ignored */;
  pub fn any(&self) -> bool; pub fn validate(&self) -> bool }
```
Every struct literal elsewhere ends with `..RayTracingSettings::all()`, so new fields break nothing:
- `tests/denoise_gpu.rs:165,301`
- `tests/rt_gpu.rs:193,253`
- `settings_menu.rs:336`

crates/engine-render-wgpu/src/post.rs, `PostUniform::from_settings`:
- `r0 = [shadows, ao, reflections, frame]`
- `r1 = [shadow_samples, ao_samples, ao_radius_m, bias (ARC_RT_BIAS)]`
- `r2 = [denoise, 0, 0, 0]`: r2.yzw are free, so the uniform (496 bytes) does not grow.

The trace pass is recorded at post.rs ~1186 with timestamps 10/11. The denoiser is sized to `trace.size()`, with timestamps 12/13.

rt.wgsl `cs_trace` (8x8 workgroups, one thread per full-resolution pixel) skips these pixels today:
- sky (depth 0) and non-lit g-buffer (g.w <= 0.5)
- sun rays when `dot(n, sun) <= 0`
- moon rays when the moon is down (`m0.w <= 0`) or `dot(n, md) <= 0`

The sun takes `r1.x` rays, the moon `max(r1.x/2, 1)`. Ray tmax is `TMAX = 1e7` with RAY_FLAG_TERMINATE_ON_FIRST_HIT. Bias is `(0.05 + 1e-4*dist) * r1.w`.

One dispatch writes:
- `out_vis` (rgba8: r sun, g moon, b sky visibility)
- `out_refl` (rgba32f)

Both are read per pixel by `post.wgsl:369-370` (`textureLoad(rt_vis_tex, ip, 0)`) and by the denoiser.

Harnesses:
- **orbit_review.rs:** `ARC_ORBIT_TIME=1` prints `"{pose}: rt {RtStats:?}; post timings {..}; gpu min as_build_ms .. glare_ms .. rt_ms .. denoise_ms .."`. It also takes `ARC_ORBIT_RT=<mode>`, `ARC_ORBIT_RT_SAMPLES=<shadow>,<ao>` (overrides `shadow_samples` after `from_mode`), `ARC_ORBIT_SIZE=WxH` (default 1280x720), `ARC_ORBIT_CLOUDS=0`, `ARC_ORBIT_FRAMES=<n>`, `ARC_ORBIT_ONLY=<poses>`, `ARC_ORBIT_DIR`, `ARC_ORBIT_PACK`, `ARC_ORBIT_SUFFIX`.
- **BLAS cap:** `ARC_RT_BLAS_PER_FRAME=0` disables it.
- **replay_dump.rs:** `ARC_REPLAY_PATH`, `ARC_DUMP_DIR`, `ARC_DUMP_SIZE`, `ARC_DUMP_RANGE=from,to`, `ARC_DUMP_EVERY`, `ARC_REPLAY_RT=<mode>` (through `from_mode`), `ARC_REPLAY_PACK`.

Review pose command (16-04a), run in bash:
```
CARGO_TARGET_DIR=C:/development/gate-target ARC_ORBIT_DIR=<dir> ARC_ORBIT_SIZE=1920x1080 ARC_ORBIT_RT=<mode> \
ARC_ORBIT_ONLY=rt_himalaya_lowsun,rt_coast_norway_150m,rt_andes_lowsun,rt_terminator_himalaya \
ARC_ORBIT_PACK=C:/development/Ar-c_engine/target/earth/gebco-l6s ARC_ORBIT_CLOUDS=0 ARC_RT_BLAS_PER_FRAME=0 ARC_ORBIT_TIME=1 \
cargo test --release -p planetary-app --features raytracing --test orbit_review orbit_review -- --ignored --nocapture --exact
```

Sahara frame (16-04c/d) uses the same `CARGO_TARGET_DIR` and `cargo test --release -p planetary-app --features raytracing --test replay_dump replay_dump -- --ignored --nocapture --exact`, with:
- `ARC_REPLAY_PATH=C:/development/Ar-c_engine/flight.path`
- `ARC_DUMP_DIR=<dir>`
- `ARC_DUMP_SIZE=1280x720`
- `ARC_DUMP_RANGE=1500,1500`
- `ARC_DUMP_EVERY=1`
- `ARC_REPLAY_PACK=C:/development/Ar-c_engine/target/earth/gebco-l6s`
- `ARC_REPLAY_RT=<mode>`

The raster reference for Sahara is the same command without `ARC_REPLAY_RT`.

Windowed replay (16-04a), run from the repo root:
```
ARC_RT=1 CARGO_TARGET_DIR=C:/development/gate-target cargo run --release -p planetary-app --features raytracing --example planetary_flight -- \
--dataset C:/development/Ar-c_engine/target/earth/gebco-l6s --replay-path C:/development/Ar-c_engine/flight.path --replay-step 0.016667 \
--present-mode fifo --rt <mode> --perf-log D:/arc-frames/clm/<name>.csv
```
The CSV columns used are frame_ms, gpu_rt_ms, gpu_as_build_ms, gpu_denoise_ms and gpu_total_ms. Skip the first 10 frames. The example parses `--rt` with `from_mode` (planetary_flight.rs:490), not with `rt_tokens_valid`.

From 261205-bic, already committed:
- `user_settings.rs:97`: `pub fn rt_tokens_valid(s: &str) -> bool`. This is an exact-match list today. Its test is at ~:518.
- `settings_menu.rs:48`: `fn rt_token(rt: Option<RayTracingSettings>) -> Option<String>`. It rebuilds the file's `rt` string from the flags. It must emit every new token, or a menu edit silently drops them. Its test is `rt_token_round_trips_through_from_mode` (~:730).
- Row helpers: `bool_row(id, label, on, disabled)` and `slider_row(..)`. `SettingValue::Choice { options: &'static [&'static str], selected }` exists.
- RT rows use `rt_off` ("needs ARC_RT=1" without the device, "needs post" with post off). Edits go through `edit_rt(|r| ..)`. `apply_settings` matches on row ids (~:309).
- The offscreen menu PNG test is `extensions/planetary/planetary-app/tests/settings_menu_png.rs`.
- `no_forbidden_crate_names` bans the substrings `wgpu` and `engine_render` in planetary-app src and examples, including new code lines.
</interfaces>
</context>

<tasks>

<task type="auto">
  <name>Task 1: Wait for the machine, then measure per-pass cost and probes (no code changes)</name>
  <files>.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md</files>
  <action>
**0. Wait.**
Quick task 261205-bic is finishing a long test run on this machine. Before any GPU run, poll (PowerShell) until both of these print nothing:
- `Get-Process cargo,rustc -ErrorAction SilentlyContinue`
- `Get-Process | Where-Object { $_.Path -like 'C:\development\gate-target*' }`

Do not stop foreign processes. Report what else was running (desktop apps) in MEASURE.md.

Check free space on C: and D:. If C: is under 2 GB, delete `C:/development/gate-target/debug/incremental` (a cache, as in the bic handoff).

Record the HEAD commit hash. All output goes to `D:/arc-frames/clm/t1/`.

**A. Baseline images and timing.**
Run the review pose command from `<interfaces>` with `ARC_ORBIT_RT=shadows`, `ARC_ORBIT_FRAMES=120` and `ARC_ORBIT_DIR=D:/arc-frames/clm/t1/base_shadows`.

Repeat it into `base_shadows_rep`. `cmp` the two directories: the noise floor must be zero, as 16-04a found. If the files are not byte-identical, record the per-pose diff counts. Later tasks then use that count as the floor.

Also render:
- `base_all` (`ARC_ORBIT_RT=all`)
- `raster` (no `ARC_ORBIT_RT`)

Dump the Sahara frame 1500 with `ARC_REPLAY_RT=shadows` into `sahara_shadows`, with `all` into `sahara_all`, and raster into `sahara_raster`. Count the pixels that differ from raster by more than 10 in any channel. Use a small Python script in the scratchpad, run with `python -I` and PIL or numpy. If PIL is missing, use the `image` crate through a scratch cargo project outside the repo.

**B. Per-effect split at 1920x1080.**
From the same runs plus `ARC_ORBIT_RT=ao` and `ARC_ORBIT_RT=reflections`, record per pose: gpu as_build_ms, rt_ms, denoise_ms, and whether the moon is up (RtStats / pose sun; moon rays add `samples/2`). Tabulate shadows, ao, reflections and all. This tests "only shadows cost".

**C. Rays-per-pixel probe (C3).**
Run `ARC_ORBIT_RT=shadows` with `ARC_ORBIT_RT_SAMPLES=1,8`, then `2,8`, then `4,8`. Tabulate rt_ms against samples. Near-linear scaling confirms the "bound by rays per pixel" inference. A flat curve refutes it. State which one you see. Save the PNGs (`spp1`, `spp2`) for later diffs.

**D. Resolution probe (upper bound for C1).**
Run `shadows` at `ARC_ORBIT_SIZE=960x540`. One quarter of the pixels is the best case for a half-resolution trace. The projected C1 saving is rt_ms(1080p) - rt_ms(540p) - an upsample estimate of 0.1 ms.

**E. Denoise probe.**
Run `shadows,denoise` at 1080p, and `shadows,denoise` with `ARC_ORBIT_RT_SAMPLES=1,8`. Report rt_ms + denoise_ms against `shadows`. This is the net cost of "fewer rays plus denoiser".

**F. Windowed replay, vsync-locked.**
Run A/B/A back to back:
- `--rt shadows`
- `--rt shadows,denoise`
- `--rt shadows`

Then a separate `--rt all` run. For each CSV, give frame_ms mean, then gpu_rt_ms, gpu_as_build_ms, gpu_denoise_ms and gpu_total_ms as mean / p99 / max. Discard and re-run any CSV whose frame_ms mean is not 16.67 +- 0.1, at most twice. If the machine never reaches vsync-lock, say so and use pose numbers only.

This also settles 16-04c's "trace 4x slower with denoise in the replay": was it real or machine state?

**G. C2 and C4 reading.**
Confirm from rt.wgsl that sky pixels, N.L <= 0 (sun and moon) and a down moon are already skipped. Night-side terrain has N.L <= 0 except near the terminator, where the rays are needed. So the only new C2 part is a per-pixel distance cap.

C4 (sub-pixel far shadows) needs caster height, which is planet data. In core it reduces to the same distance cap, so it is folded into C2. 16-04d already showed that caster-side triangle cuts leave gpu_rt_ms unchanged. No probe is possible without code. C2 is therefore built in Task 2 and judged in Task 4.

**H. Gate baseline.**
Run these and record which tests fail before any change:
- `cargo test -p xtask --locked`
- `cargo test -p engine-render-wgpu`, without `--features raytracing`

Expected pre-existing failures:
- xtask `sdk_usage_names_exist_in_source` (`--bathymetry-scale`)
- `denoise_gpu::a_moving_camera_leaves_no_ghost_trail` without the feature

Later gates compare against this list.

**Write MEASURE.md** with:
- every table
- machine state
- the drop rule, written out: an option ships if its net saving on the four poses at 1080p (median of per-pose rt_ms + denoise_ms + any new pass) is >= 0.2 ms OR >= 10 percent of gpu_rt_ms, and that saving is larger than the run-to-run spread from A and F
- a BUILD / SKIP decision for C1, C2 and C3, with the numbers behind it

C3 is BUILD only if the spp1 or spp2 numbers meet the rule. C1 is BUILD only if the D projection meets it. C2 is always BUILD here and is judged after implementation in Task 4.

Commit MEASURE.md alone (`docs(261205-clm): RT shadow cost measurement`).
  </action>
  <verify><automated>test -f C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && grep -q "gpu_rt_ms" C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && grep -q "frame_ms" C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && grep -Eq "C1.*(BUILD|SKIP)" C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && ls D:/arc-frames/clm/t1/base_shadows/*.png</automated></verify>
  <done>MEASURE.md holds:
- the per-pass split (as_build / trace / denoise), per effect and per pose
- the rays-per-pixel curve, with the inference confirmed or refuted
- the 540p bound
- the replay A/B/A with frame_ms
- the noise floor
- pre-existing gate failures
- a BUILD/SKIP per candidate

Baseline PNGs exist on D:. No source file is changed.</done>
</task>

<task type="auto" tdd="true">
  <name>Task 2: Tokens, uniform plumbing and the cheap shader options (C2 distance cap, C3 shadow rays)</name>
  <files>crates/engine-render/src/post.rs, crates/engine-render-wgpu/src/post.rs, crates/engine-render-wgpu/src/shaders/rt.wgsl, crates/engine-render-wgpu/tests/rt_gpu.rs</files>
  <behavior>
    - `from_mode("shadows")` equals today's value. New fields are at their defaults: `shadow_max_m == 0.0` (no cap), `shadow_half == false`.
    - `from_mode("shadows,shadow_km=30")` gives `shadow_max_m == 30_000.0`.
    - `from_mode("shadows,shadow_rays=1")` gives `shadow_samples == 1`.
    - Out-of-range or non-numeric values are ignored like unknown tokens and keep the default: `shadow_rays=0`, `shadow_rays=17`, `shadow_km=-1`, `shadow_km=nan`, `shadow_km=x`.
    - `validate()` rejects a non-finite or negative `shadow_max_m`.
    - GPU (tests/rt_gpu.rs plate-over-sphere scene, existing skip pattern): `shadow_km` beyond the shadow distance gives the same image as no token. A `shadow_km` shorter than the camera-to-strip distance removes the strip shadow. `shadow_rays=1` still darkens the strip. No new token is byte-identical to the current output.
  </behavior>
  <action>
Implement only the candidates Task 1 marked BUILD. C2 is always built. If C3 is SKIP, leave out `shadow_rays`.

**In `RayTracingSettings` (engine-render/src/post.rs):**
- Add `pub shadow_max_m: f32`: the shadow distance cap in metres, 0 = no cap. It is generic: no planet terms.
- Add `pub shadow_half: bool`. Task 3 uses it. Add it here only if C1 is BUILD, so the uniform layout is settled once.
- Defaults in `all()`: 0.0 and false.

**In `from_mode`:**
- Keep the exact-match arms.
- Add prefix arms with `strip_prefix`:
  - `shadow_rays=<u32 1..=16>` sets `shadow_samples`
  - `shadow_km=<f32 finite > 0>` sets `shadow_max_m = km * 1000`
  - `shadow_half` sets the flag
- The tokens are modifiers like `denoise`: they enable no effect alone.
- Update the doc comment.
- Extend `validate()`.
- Unit tests go in the existing test module of that file. Write them first.

**In engine-render-wgpu post.rs `from_settings`:**
- `u.r2[1] = shadow_half as f32`
- `u.r2[2] = shadow_max_m`
- `shadow_rays` already reaches `r1.x`
- Update the `r2` field doc.

**In rt.wgsl, inside the `post.r0.x > 0.5` branch:**
- When `post.r2.z > 0.0 && dist > post.r2.z`, skip both the sun and the moon disc rays and leave vis.x/y at 1.0 (unshadowed). Measure-first: no fade band unless Task 4's images show a visible seam. If they do, add a smoothstep over the last 10 percent there.
- AO and reflections are untouched.
- With `r2.z == 0` the code path is the current one, so default output stays byte-identical.

**GPU tests:**
Add the GPU tests above to tests/rt_gpu.rs, reusing `shot`, `post` and `plate`. Pick the camera-to-strip distance from the existing test's geometry: the comment there gives the pixel size and strip location.

Commit: `feat(261205-clm): RT shadow distance cap and shadow ray count tokens`.
  </action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render post:: && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --test rt_gpu && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu -- --skip a_moving_camera_leaves_no_ghost_trail</automated></verify>
  <done>
- Token parsing tests pass.
- The GPU tests show the cap and ray-count behaviour on the Arc B580.
- The engine-render-wgpu suite shows no new failure beyond Task 1's pre-existing list, and the raster goldens pass.
- Default uniforms are unchanged except for zeros in r2.yz.
  </done>
</task>

<task type="auto" tdd="true">
  <name>Task 3: Half-resolution shadow trace with depth/normal-aware upsample (C1, only if Task 1 says BUILD)</name>
  <files>crates/engine-render-wgpu/src/rt/trace.rs, crates/engine-render-wgpu/src/shaders/rt.wgsl, crates/engine-render-wgpu/tests/rt_gpu.rs</files>
  <behavior>
    - With `shadow_half` off, the trace records one dispatch exactly as today, and the image is byte-identical to the no-token output.
    - With `shadow_half` on, at a static camera the plate shadow strip in rt_gpu.rs is present: its mean luma is within 10 percent of the full-resolution strip. Pixels away from the strip edge are equal to full resolution within 2 luma.
    - The upsample does not bleed across a depth discontinuity. Add a GPU test where the plate edge overlaps the sphere silhouette: the sphere pixels next to the lit plate edge keep their full-resolution visibility within 8 luma.
  </behavior>
  <action>
If MEASURE.md marks C1 SKIP: do not change code. Record "C1 skipped: <numbers>" for the SUMMARY and continue to Task 4.

Otherwise, shadows only: AO and reflections stay full resolution and their outputs are untouched. The full-resolution targets `out_vis` / `out_refl`, `post.wgsl` and the denoiser do not change.

**New entry point `cs_shadow_half` in rt.wgsl:**
- One thread per half-resolution texel: `size = ceil(screen/2)`.
- Each thread traces the sun and moon disc for one source pixel of its 2x2 block. The source pixel is the block's top-left; offset it by `frame & 3` only when `r2.x` (denoise) is on, so stills stay reproducible.
- It uses the same skips, bias and noise as `cs_trace`, including the Task 2 distance cap. Factor the sun/moon block into a shared fn so the code is not duplicated.
- It writes an rgba16float half texture: x sun, y moon, z = the source pixel's view distance `dist` (0 for sky/unlit), w unused.

**Why a separate dense dispatch:** tracing one lane in four inside `cs_trace` would leave 3/4 of each SIMD wave idle during traversal and save little.

**In `cs_trace`, when `post.r2.y > 0.5`:**
- Skip its own sun/moon rays.
- Read the 4 nearest half texels (`textureLoad`, clamped).
- Weight each by bilinear weight × `exp(-abs(z_i - dist) / (0.02 * dist + 0.1))` × `max(dot(n, n_i), 0)^8`. Read `n_i` from `gbuf` at the texel's source pixel.
- If the weight sum is below 1e-4, take the texel with the closest z.
- Write the result into vis.x/y. vis.z (AO) and refl are computed as today.

**In trace.rs:**
- Add the half texture (created lazily on the first `shadow_half` frame, and resized with the pass).
- Add a second pipeline from the same module, entry `cs_shadow_half`.
- The half pass writes the texture as storage in its own group. `cs_trace` reads it through a new `layout2` binding 3 (`texture_2d<f32>`, non-filterable), bound to a 1x1 dummy when the flag is off.
- `record` takes `half: bool` (from the post settings at the post.rs call site). Record the half pass first, then the main pass.
- Timestamps: the begin stamp goes on the first pass, the end stamp on the last pass, so gpu_rt_ms covers both.
- If adding the parameter touches `crates/engine-render-wgpu/src/post.rs`, edit only the `trace.record(..)` call (~line 1188).

**Tests:** GPU tests in tests/rt_gpu.rs as in `<behavior>`, written first.

Commit: `feat(261205-clm): half-resolution RT shadow trace with depth/normal-aware upsample`.
  </action>
  <verify><automated>CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu -- --skip a_moving_camera_leaves_no_ghost_trail</automated></verify>
  <done>
- `shadow_half` traces at half resolution and upsamples without bleeding across depth edges (GPU tests pass).
- With the flag off, output is byte-identical and the pass count is unchanged.
- Or: C1 is skipped with its numbers recorded.
  </done>
</task>

<task type="auto">
  <name>Task 4: Measure the built options, compare images, drop what does not pay</name>
  <files>.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md, crates/engine-render/src/post.rs, crates/engine-render-wgpu/src/post.rs, crates/engine-render-wgpu/src/shaders/rt.wgsl, crates/engine-render-wgpu/src/rt/trace.rs, crates/engine-render-wgpu/tests/rt_gpu.rs</files>
  <action>
Same machine-idle check and conditions as Task 1. Output goes to `D:/arc-frames/clm/t4/`. Use a release build of the current HEAD.

**1. No-token identity.**
Re-render `ARC_ORBIT_RT=shadows` and `all` on the four poses, plus the Sahara `shadows`, `all` and raster frames. `cmp` each with the Task 1 baselines. They must be byte-identical, or within the recorded noise floor. Any difference is a bug: fix it before going on.

**2. Per option, at 1080p.**
For each built option, render the four poses with `ARC_ORBIT_RT=shadows,<token>`. Suggested values:
- `shadow_km=` 10, 30 and 100
- `shadow_rays=` 1 and 2, each with and without `denoise`
- `shadow_half`, with and without `denoise`
- the best combination of the above

Record as_build / rt / denoise ms, and the net saving against `base_shadows` (rt + denoise + any new pass).

For the most promising setting of each option, run the windowed replay A/B/A (`--rt shadows`, `--rt shadows,<token>`, `--rt shadows`). Require vsync-locked frame_ms and report it.

**3. Image comparison.**
For each option's chosen setting:
- Per pose, count the pixels that differ from base_shadows by more than 8/255, and the share among the RT-affected pixels (base vs raster > 8/255), as 16-04e did.
- Sahara frame 1500: count the pixels that differ from raster by more than 10 and by more than 40 in any channel. It must not exceed the Task 1 `sahara_shadows` count by more than the noise floor. A regression of the 16-04d blotch fix blocks shipping.
- Build side-by-side crops (base | option | amplified diff) with a scratch Python script (`python -I`), and READ every crop PNG yourself with the Read tool. Describe what changed in words: shadow edges, penumbra, upsample halos, missing far shadows, seams at the cap distance.
- If a cap seam is visible, add the 10 percent smoothstep fade in rt.wgsl, re-render and re-view it.

**4. Decide.**
Apply the Task 1 drop rule.

If an option fails:
- Remove its code: token arm, field, uniform slot, shader branch and its tests. Use `git revert` of its commit if it is self-contained, or a follow-up commit.
- Re-run `cargo test -p engine-render-wgpu --features raytracing`.

If an option looks clearly worse in the viewed crops, it still ships as opt-in, since it is the user's choice. Report the visual cost plainly.

Append the results tables, the diff counts, the crop paths on D: and the SHIP/DROP verdicts to MEASURE.md.

Commit: `docs(261205-clm): option measurements and verdicts`, plus any revert commit.
  </action>
  <verify><automated>grep -Eq "(SHIP|DROP)" C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && grep -q "frame_1500\|frame 1500" C:/development/Ar-c_engine/.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-MEASURE.md && CARGO_TARGET_DIR=C:/development/gate-target cargo test -p engine-render-wgpu --features raytracing --test rt_gpu</automated></verify>
  <done>
- The no-token RT and raster outputs are proven byte-identical to the Task 1 baseline.
- Every built option has per-pose timings, a vsync-locked replay A/B/A with frame_ms, pixel-diff counts on the four poses and Sahara frame 1500, viewed crops described in words, and a SHIP/DROP verdict.
- The code of dropped options is removed.
  </done>
</task>

<task type="auto">
  <name>Task 5: F1 menu items, settings-file tokens, docs and gates (after 261205-bic has a SUMMARY)</name>
  <files>extensions/planetary/planetary-app/src/user_settings.rs, extensions/planetary/planetary-app/src/settings_menu.rs, docs/sdk-usage.md, docs/limitations.md, docs/architecture/adr/0029-experimental-ray-tracing.md, .planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-SUMMARY.md</files>
  <action>
**Precondition.** Poll until `test -f C:/development/Ar-c_engine/.planning/quick/261205-bic-in-engine-settings-box-f1/261205-bic-SUMMARY.md` succeeds and no cargo process is running. Then read that SUMMARY and `HANDOFF-1-3.md`. Re-read `user_settings.rs` and `settings_menu.rs` at HEAD: bic task 4/5 may have changed them since this plan was written. Adapt to what they hold now.

If no option shipped, skip steps 1 to 3. Only document the measurements and the dropped options in docs/limitations.md and the ADR addendum, then run the gates.

**1. `rt_tokens_valid` (user_settings.rs).**
Accept each shipped token:
- `shadow_half`: exact match
- `shadow_rays=<1..=16>` and `shadow_km=<finite > 0>`: parsed exactly as `from_mode` parses them

Keep rejecting unknown or out-of-range values. Extend its test with good (`shadows,shadow_km=30`) and bad (`shadow_rays=0`, `shadow_km=x`) cases.

**2. `rt_token` (settings_menu.rs).**
Emit the shipped tokens:
- `shadow_half` when on
- `shadow_rays=N` when `shadow_samples != 4`
- `shadow_km=<km>` when `shadow_max_m > 0`

Format the km value so it re-parses to the same f32. Extend `rt_token_round_trips_through_from_mode` with every new token, and add an assert that each emitted string passes `rt_tokens_valid`.

**3. Menu rows (settings_menu.rs).**
Add rows after `rt_shadows`, only for shipped options:
- `rt_shadow_res`, Choice ["full", "half"]
- `rt_shadow_rays`, Choice ["4", "2", "1"]
- `rt_shadow_dist`, Choice ["unlimited", "100 km", "30 km", "10 km"]: use the measured values from Task 4 if they differ

Disabled state: `rt_off.or_else(|| (!flag(|r| r.shadows)).then_some("needs RT shadows"))`. The rows grey out when the RT device is inactive, with post off, or with shadows off.

Apply each row in `apply_settings` through `edit_rt(|r| ..)`, so `refresh_rt` and the file `touch` run as for the other RT rows.

Add unit tests in the existing module:
- the rows exist and are disabled without `rt_device`
- choosing "half" sets `shadow_half` and the saved `rt` string carries the token

Keep within `no_forbidden_crate_names`: no `wgpu` or `engine_render` substrings.

Re-run the offscreen menu PNG test (`tests/settings_menu_png.rs`, using the run command in its doc comment). READ the PNG and confirm the new rows are visible and the window is not clipped.

**4. Docs.**
- **docs/sdk-usage.md:** In the `--rt` row, add the shipped tokens with their syntax, ranges and defaults, and that they are modifiers (off by default, not in `all`). Update the settings-file `rt` row. Name only shipped tokens: the xtask test checks that names exist in source.
- **docs/limitations.md:** Extend the "Ray tracing is an experiment" bullet. Cover what each shipped option changes visually (from Task 4's viewed crops), and that the distance cap removes far shadows by design. Add the measured cost split (trace vs AS build vs denoise), and the dropped options with their numbers.
- **ADR-0029:** Add "Addendum 2026-12-05: shadow cost options (quick 261205-clm)". Cover:
  - the per-pass measurements and the rays-per-pixel finding
  - the drop rule
  - the shipped and dropped options
  - that the cap is a generic metre value (core stays planet-agnostic)
  - that `--rt-casters` remains the recommended CPU-side saving

**5. Gates (bash, `export CARGO_TARGET_DIR=C:/development/gate-target`).**
- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo clippy --workspace --all-targets --features planetary-app/raytracing -- -D warnings`
- `cargo test -p engine-render -p engine-sdk`
- `cargo test -p engine-render-wgpu --features raytracing` and without the feature (expect only Task 1's pre-existing failure)
- `cargo test -p planetary-app --lib`, and `cargo test -p planetary-app --lib --features debug-overlay`
- `cargo test -p xtask --locked` (expect only the pre-existing failure, unless the docs edit fixed it)
- `cargo run --locked -p xtask -- check-deps`
- `cargo run --locked -p xtask -- check-canary`
- `cargo deny check`

Then start the planetary-app integration suite ONCE in the background, logged on D:: `cargo test -p planetary-app -- --skip no_wall_clock_in_planetary_crates --skip wall_clock_only_in_telemetry_module > D:/arc-frames/clm/planetary-tests.log 2>&1`. Record its result, or "unfinished" with the log path.

**6. SUMMARY.**
Write `261205-clm-SUMMARY.md`. It covers:
- commits
- the per-pass split
- shipped options with timings (frame_ms next to gpu_rt_ms) and image diff numbers
- dropped options with the numbers that dropped them
- viewed-image observations
- deviations and gate results

Commit the code, docs and SUMMARY: `feat(261205-clm): RT shadow options in the F1 menu and settings file; docs`.
  </action>
  <verify><automated>test -f C:/development/Ar-c_engine/.planning/quick/261205-bic-in-engine-settings-box-f1/261205-bic-SUMMARY.md && cd C:/development/Ar-c_engine && export CARGO_TARGET_DIR=C:/development/gate-target && cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --features planetary-app/raytracing -- -D warnings && cargo test -p planetary-app --lib && cargo test -p planetary-app --lib --features debug-overlay && cargo test -p engine-render-wgpu --features raytracing && cargo run --locked -p xtask -- check-deps && cargo deny check && test -f .planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-SUMMARY.md</automated></verify>
  <done>
- Shipped options are in the F1 menu, greyed out without the RT device, post, or RT shadows.
- File tokens validate, and a menu edit round-trips them.
- The menu PNG has been viewed.
- docs/sdk-usage.md, docs/limitations.md and the ADR-0029 addendum are updated.
- All gates pass, except the failures recorded as pre-existing in Task 1.
- The SUMMARY is written and committed.
  </done>
</task>

</tasks>

<threat_model>
## Trust Boundaries
| Boundary | Description |
|----------|-------------|
| CLI / settings file to `from_mode` / `rt_tokens_valid` | user text parsed into RT settings, including numeric token values |
| settings to GPU uniform | the cap and flags reach the shader |

## STRIDE Threat Register
| Threat ID | Category | Component | Disposition | Mitigation Plan |
|-----------|----------|-----------|-------------|-----------------|
| T-clm-01 | T | `shadow_rays=`, `shadow_km=` parsing | mitigate | parse as u32 / f32. Out-of-range, NaN, infinite or negative values are ignored in `from_mode` and rejected by `rt_tokens_valid` and `validate()`. Unit tests cover them. |
| T-clm-02 | D | GPU work per frame | mitigate | rays stay bounded by `shadow_samples <= 16`. The half pass adds at most a quarter-size dispatch. Everything is opt-in. |
| T-clm-03 | I | settings file rewrite dropping tokens | mitigate | `rt_token` round-trip test, plus an assert that every emitted string validates |
</threat_model>

<verification>
- Task 1's numbers decide what gets built.
- No-token RT output and RT-off raster output are byte-identical to the Task 1 baseline. The raster goldens pass.
- Each shipped option meets the drop rule with vsync-locked replay evidence and viewed images.
- Gates listed in Task 5 pass, apart from the failures recorded as pre-existing.
</verification>

<success_criteria>
- The user can choose cheaper RT shadows (via `--rt`, the settings file or the F1 menu) for each option that measurably saves GPU time.
- The default look and cost are unchanged.
- Every claim in the SUMMARY is backed by numbers and images taken on this machine in a vsync-locked state.
</success_criteria>

<output>
After completion, create `.planning/quick/261205-clm-rt-shadow-optimizations/261205-clm-SUMMARY.md`
</output>
