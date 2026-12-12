# Phase 39 verification

| Requirement | Status | Evidence |
|---|---|---|
| CRASH-01 | complete | `crates/engine-diagnostics/tests/crash_report.rs` (subprocess panic: default output kept, report with message, location, frame, adapter, counters, recent log, backtrace line; idempotent; two panics; hang guard), `crash::tests`, `engine-sdk/tests/crash_hook.rs`; `run_app` installs it, opt-out `ARC_CRASH_REPORT=0` |
| CRASH-02 | complete for assets and streaming | `memory` module and tests; `streaming.cpu` fed by `planetary-terrain`; `DiagnosticsSnapshot::cpu_memory` used by the planetary overlay snapshot. Jobs counter not provided (limitation, ADR-0054) |
| CRASH-03 | complete | error policy in ADR-0054 and `docs/sdk-usage.md`; baseline 7 allocations and 1762 bytes per headless frame from `cargo test -p alloc-bench -- --nocapture` |

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps`, `cargo test -p engine-diagnostics -p engine-assets -p engine-sdk -p engine-streaming -p alloc-bench -p xtask`, `sdk_only` of planetary-app and conventional-3d, planetary-app `overlay_snapshot` lib tests. The slow planetary debug suites were not run.

Limits: only Rust panics are reported; frame number is the last frame started; the log ring sees what the global filter passes; no jobs memory counter; no engine allocation counter or arena.
