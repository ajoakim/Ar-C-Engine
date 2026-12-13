# Phase 54 verification

| Requirement | Status | Evidence |
|---|---|---|
| PERF-01 | complete | `any_thread_count_gives_the_single_thread_image` (2, 3, 7 threads, two sheets); `--threads`, `lab.threads` in `docs/sdk-usage.md` |
| PERF-02 | complete | `bvh_matches_brute_force_on_a_soup_and_stays_small`, `bvh_matches_brute_force_on_the_sample_model`; memory asserted at most 68 bytes per triangle |
| PERF-03 | complete | `lab_perf_bench.rs` numbers in the summary; no timing assert in any non-bench test |
| debt | complete | ADR-0068; `gpu_lab` reference at 2 levels (480 px) and noise-floor test (1200 px) on WARP and Intel Arc |

Checks: `cargo test --release -p conventional-3d` (all pass), see the final milestone gate in Phase 55 for fmt, clippy, check-deps, docs policy. Limits: Linux and macOS GPU not run here; hardware parity measured on one adapter; the reference pixel (491, 650) at 1200 px stays a parallax branch flip.
