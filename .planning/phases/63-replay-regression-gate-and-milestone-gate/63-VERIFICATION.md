# Phase 63 verification

- GAT-01 pass: `physics-demo/tests/replay.rs` (3 golden traces replay bit for bit; 13 changed parameters fail); `pool_demo --record/--verify` run by hand on break.
- GAT-02 pass: `physics-demo/tests/pool_gate.rs` (3 goldens, 12 controls rejected, plain scenes accepted); a golden was viewed and the contact-sheet flow ran.
- GAT-03 pass: `step_bench.rs`, `pool_bench.rs` print times (not asserted); `spikes/alloc-bench/tests/physics_allocations.rs` asserts flat live bytes and a flat count per step.
- GAT-04 pass: limitations, assumptions, sdk-usage, ADR-0079, dependency-direction updated; CI steps added (not run on CI); fmt, clippy -D warnings on physics-core, physics-demo and alloc-bench, tests of those plus xtask, and `check-deps` pass locally.
