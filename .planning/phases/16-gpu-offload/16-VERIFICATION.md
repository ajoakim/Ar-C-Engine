---
phase: 16-gpu-offload
verified: 2026-12-05T00:00:00Z
status: gaps_found
score: 5/7 must-haves verified
gaps:
  - truth: "16-04c: dashed bright shoreline line and reflection dashes are gone (plan truth and success criterion)"
    status: failed
    reason: "16-04c-SUMMARY states the dashes are UNCHANGED by the denoiser; deferred to 16-04e, but 16-04e does not address them (no mention). Not covered by any later roadmap item."
    artifacts:
      - path: ".planning/phases/16-gpu-offload/16-04c-SUMMARY.md"
        issue: "criterion explicitly not met"
    missing:
      - "Accept via override (denoiser is opt-in, partial value delivered) or add a follow-up plan for shoreline dash / reflection geometry"
  - truth: "Workspace tests are green (xtask and engine-render-wgpu without raytracing)"
    status: failed
    reason: "Two known test failures left open across 04c, 04d, 04e."
    artifacts:
      - path: "docs/sdk-usage.md"
        issue: "no mention of --bathymetry-scale (flag exists in planetary_flight.rs:416 and its doc comment); xtask sdk_usage_names_exist_in_source fails. Fix: add one line for --bathymetry-scale to the planetary_flight section."
      - path: "crates/engine-render-wgpu/tests/denoise_gpu.rs"
        issue: "a_moving_camera_leaves_no_ghost_trail has no skip: without raytracing, Scene::new returns None, ghost_pixels returns 0 and the assertion 0 > 2*5 fails. The file header says it skips cleanly; the other tests in the file pass without the feature only because their assertions are vacuous. Fix: early return when the scene is None (or cfg-gate the file on feature raytracing)."
    missing:
      - "One-line doc edit in docs/sdk-usage.md"
      - "Skip/cfg gate in denoise_gpu.rs ghost test"
deferred: []
human_verification:
  - test: "View RT review set crops (D:/arc-frames/04c, 04d, 04e) for denoise grain, caster shadows, morph_blas look"
    expected: "No blotchy grain with denoise; shadows from off-screen casters present with --rt-casters; no false hard-edged dark dashes on flat terrain after bias 1e-4"
    why_human: "Visual claims cannot be checked from code"
  - test: "Re-run replay on the Arc B580 and confirm gpu_rt_ms about 1.4 ms with vsync-bound frame_ms 16.67"
    expected: "Claimed 9 ms is machine state (power/clock), not regression; 04e table shows 1.44 vs 1.60 vs 1.29 back-to-back"
    why_human: "Hardware-dependent timing"
  - test: "Decide whether 4 poses under the 99.5% pixel tolerance (alps, andes, fjord, himalaya 99.39%) are acceptable"
    expected: "Baseline spends 900-leaf budget off-screen, so caster/culling run shows more detail; deviation is expected"
    why_human: "Judgement on crops D:/arc-frames/04d/nc_crop_*.png; explanation is plausible but unverified here"
  - test: "Run the two skipped sdk_only tests: cargo test -p planetary-app --test sdk_only (CARGO_TARGET_DIR=C:/development/gate-target)"
    expected: "Pass. Grep shows Instant/SystemTime/HashMap only in telemetry.rs, so they should"
    why_human: "The 04e suite skipped them (--skip) with no recorded reason; I did not run them"
---

# Phase 16: GPU offload verification

**Goal:** Move CPU work to the GPU where measurement says it pays, with capability negotiation and CPU fallback, CPU as truth; GPU paths off by default until a benchmark shows a win.
**Mode:** Initial. Evidence from code reads, git log, logs. No cargo run (disk).

## Observable truths

| # | Truth | Status | Evidence |
|---|-------|--------|----------|
| 1 | 16-01..03 delivered (profile, compute framework with `--gpu-cull`, GPU tile spike) and marked done | VERIFIED (not deeply re-audited) | Roadmap checked, earlier-plan commits in log; not re-inspected in depth |
| 2 | 04a telemetry: per-pass ms plus CSV columns, `prepare(&[&DrawCommand])` seam | VERIFIED | commits a69b9a0, c97d5de; `blas_deferred` in rt/scene.rs |
| 3 | 04b BLAS build cap, nearest first, deferred meshes out of TLAS | VERIFIED | commits ee7b72f, fd73555; gpu_tests.rs:387-393 asserts 8 built, 56 deferred, 8 instances, then settles at 64/0 |
| 4 | 04d caster-aware CPU selection, generic RT-only draw list, off by default | VERIFIED | `lod/caster.rs` in planetary-core; `--rt-casters` flag (planetary_flight.rs:480) opt-in; commits 969ada7, 0b08a52, e6a4ffe |
| 5 | 04e morph-aware BLAS, `morph_blas` token off by default and not in `all` | VERIFIED | post.rs:191,206,223 plus unit test at 448; rt/morph.rs; GPU tests in rt/gpu_tests.rs:630 |
| 6 | 04c denoiser opt-in, variance and no-ghost, dashes removed | FAILED (partly) | `denoise` token present, default off (post.rs:222, test 443); but the dashed shoreline/reflection criterion is unmet (own SUMMARY) |
| 7 | Gates green on final tree | FAILED | the two failing tests above |

Score 5/7.

## Classification of the open items

1. **xtask `--bathymetry-scale`**: BLOCKER-lite, trivial. The flag is real (planetary_flight.rs:416) and docs/sdk-usage.md has no mention. A one-line doc edit fixes it. Red xtask hides new regressions, so fix it before closing.
2. **ghost-trail test without `raytracing`**: WARNING, a test bug. The test lacks the skip its header promises. Add `let Some(..) = Scene::new() else { return }` at the top of the test (or the file-level cfg). Not a code defect.
3. **04c dash criterion not met**: BLOCKER against the plan criterion, mitigated because the denoiser is opt-in and the SUMMARY is honest. Nothing later in the roadmap covers it (04e did not touch it, and the deferred note "16-04e" is wrong). Needs an override or a follow-up.
4. **99.5% tolerance on 4 poses**: WARNING, plausible explanation recorded, needs a human look at the crops (human_verification).
5. **gpu_rt_ms 1.4 vs 9 ms**: UNCERTAIN, supported by a back-to-back table in 04e (1.29 to 1.60 under identical vsync state), but hardware dependent. Human item.
6. **Bias 1e-5 to 1e-4**: Real (rt.wgsl:91), out-of-plan, documented and tested by pixel counts in 04d. It only affects the opt-in RT path (`--rt`), so default raster output is unchanged. WARNING: record it in the ADR addendum or accept in review. Not a gap.
7. **planetary-app suite**: Confirmed in the log: 27 `test result: ok`, 0 FAILED, SUITE-EXIT 0. Caveat: it ran with `--skip` on two sdk_only tests (no_wall_clock_in_planetary_crates, wall_clock_only_in_telemetry_module) and no reason is recorded. A grep finds banned tokens only in telemetry.rs, which is the allowed place, so they likely pass. Unrun, so human item.

## Other

- G-04 is not present in .planning/REQUIREMENTS.md (grep empty), although plans claim `requirements-completed: [G-04]`. Traceability gap, WARNING.
- Roadmap says 16-04f is deferred and not planned, which is consistent with the "off by default" goal. Fine.
- Anti-patterns: wall clock confined to telemetry.rs. No stubs found in the files read.

## Gaps summary

No goal-level failure. The RT work is real, wired and opt-in. What blocks a clean pass is two small test/doc fixes (minutes of work) and one unmet plan criterion (the dashed shoreline) that needs an explicit decision (override or follow-up plan).

---
_Verifier: Claude (gsd-verifier)_
