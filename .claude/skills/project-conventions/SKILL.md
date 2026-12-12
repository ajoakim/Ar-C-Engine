---
name: project-conventions
description: Repo rules learned from CI failures (line endings, wall clock, dependencies, GPU test skips, CPU-twin float bans). Background knowledge for any edit.
user-invocable: false
---
- Many files use CRLF: preserve line endings in scripted edits and assert the replacement applied.
- Check exit codes, never judge by piped `tail`; gate pushes with `&&` on fmt, clippy, tests.
- `Instant` only in `planetary-app/src/telemetry.rs` or files named `*_bench.rs`.
- New dev-dependencies of planetary crates must be added to the pinned list in `extensions/planetary/planetary-app/tests/sdk_only.rs`; commit `Cargo.lock` when deps change (CI uses `--locked`).
- CPU twins of GPU kernels avoid banned float ops (`powi`, `log2`; see `banned_ops.rs`).
- GPU tests skip on "paravirtual" adapters and some on software ones. No workarounds: root-cause WARP/llvmpipe problems. Known: FXC folds the unsigned wrap compare `(x+1+K) < (x+1)` to false (carry with `a > ~b` instead; repro in planetary-core/tests/fxc_carry_repro); DXC 1.8.2505 on PATH crashes wgpu 30 render pipelines whose shaders contain loops (repro in tests/dxc_loop_repro); software-adapter devices default to FXC.
- `docs/sdk-usage.md` must name every flag/env var (docs_policy test). Planetary code only in the planetary extension; `cargo xtask check-deps` must pass.
- A push cancels the in-progress CI run: wait for it to finish first.
