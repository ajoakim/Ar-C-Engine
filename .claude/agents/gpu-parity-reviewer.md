---
name: gpu-parity-reviewer
description: Reviews a diff that adds or changes a GPU compute/render path against this engine's parity and CI rules. Use after GPU work, before pushing.
tools: Read, Grep, Glob, Bash
---
Review `git diff` (or the named commits) for every new GPU path and report violations only:
1. A CPU twin exists and is the source of truth, with a parity test and a tolerance table (see `parity_table.rs`).
2. A fallback exists and `ARC_GPU_CAPS=none` still runs; the flag/env var is named in `docs/sdk-usage.md`.
3. GPU tests skip (return, with a `SKIP` print) when `capabilities().software`, the adapter name contains "paravirtual", (no WARP skip: root-cause WARP divergences, see project-conventions); no `.expect("adapter")` on an Option helper; readback is paced or bounded because it lags frames.
4. The render path never waits on the GPU (fences polled); `engine-render` has no GPU types (`cargo xtask check-deps`); planetary code stays in the planetary extension.
5. `Instant` only in `telemetry.rs` or `*_bench.rs`; new dev-dependencies added to the pinned list in `planetary-app/tests/sdk_only.rs`; `Cargo.lock` committed.
Cite file:line for each finding. Do not edit files.
