# Phase 40 verification

| Requirement | Status | Evidence |
|---|---|---|
| SPAN-01 | complete | `spans::tests` (bounded ring, drop count, per-thread, disabled stores nothing); disabled path is one relaxed atomic load |
| SPAN-02 | partial: frame stages, streaming and jobs complete; individual render passes are not spans | `engine-sdk/tests/profiler_spans.rs`, `debug-ui` tests; job spans need `ARC_PROFILER=1`; individual render passes are not spans (limitation) |
| SPAN-03 | complete | `engine-diagnostics/tests/span_ring_bench.rs`: release 91 ns baseline, 68 ns disabled, 248 ns enabled (about 160 ns added); budgets asserted in debug builds |

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps`, `cargo test -p engine-diagnostics -p debug-ui -p engine-sdk -p engine-streaming -p xtask`, `sdk_only` of planetary-app and conventional-3d, planetary-app `overlay_snapshot` lib tests (feature `debug-overlay`). The slow planetary debug suites were not run.

Limits: ring off by default and process-global; last 8192 spans; no per-frame bars or export; no render-pass spans.
