# Phase 27 Verification

Date: 2026-12-06. Local machine: Windows 11, hardware adapter (HDR and compute GPU tests skip on WARP, paravirtual and software adapters, so CI does not run them).

| Requirement | Status | Evidence |
|-------------|--------|----------|
| TAA-01 | verified | Halton(2,3) jitter as a clip-space translation (CPU tests in `taa.rs`), `velocity` pass for static (depth reprojection) and moving (`SceneState::taa_motion`) geometry; `taa_gpu::a_moving_draw_gets_its_own_motion_vectors...`. f64 precision untouched: jitter is applied to f32 camera-relative matrices only. |
| TAA-02 | verified | `taa_gpu`: edge coverage error 0.40 (off) to 0.046 (static), 0.018 (scripted sub-pixel pan). Flag off by default. Measured on a synthetic edge, not on a textured scene. |
| TAA-03 | verified (synthetic) | `taa_gpu::the_upscaler_reconstructs_edges...`, `sheet_taa_up.png` viewed: aliased, native TAA, scale 0.7, scale 0.5. Not reviewed on a textured moving scene. |
| TAA-04 | verified | trail rejected in one frame (`taa_ghost_rejected.png` viewed), reset frame equals a fresh frame, scale change equals a fresh frame, `HistoryTracker` unit tests (first frame, resize, scale, reset); rebase falls through `camera_motion` to a reset. |
| OIT-01 | verified | `oit_gpu`: GPU vs CPU resolve 0.65/255; vs sorted reference 45/255 (approximation, documented); order independent within 1 level. |
| OIT-02 | verified | depth test against an opaque occluder, flag, per-pass timing (`oit-accum`, `oit-resolve`), composes with TAA (`oit_composes_with_taa`) and with exposure (blended before `composite`). |
| GRADE-01 | verified | `finish_gpu`: operators vs CPU, inactive grade bit-identical, LUT identity and swap, vignette; `frame_baseline`/`image_diff` goldens unchanged. |
| GRADE-02 | verified | `exposure_hist_gpu`: GPU vs CPU histogram, black image, fallback equals grid frame; `ARC_GPU_CAPS=none` run. |

Gates: see the hand-back (cargo fmt, clippy workspace all-features -D warnings, check-deps, xtask tests, crate tests). Skipped locally: appearance_handover and dataset_descent_gate (very slow debug suites).
