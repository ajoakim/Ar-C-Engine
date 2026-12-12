---
phase: 36
plan: 01
requirements-completed: [JOB-01, JOB-02, JOB-03]
---
# 36-01 summary: counters, helping wait, ordered map, stats

**Built:** `JobCounter` (`counter.rs`, guard-on-drop decrement), `JobSystem::submit_counted`, `help_one`, `wait_counter`, `JobHandle::wait_helping`, `map`, `stats()` / `JobStats`; the worker run step became `run_entry` shared by workers and helpers.

**Files:** `crates/engine-jobs/src/{counter,scheduler,lib}.rs`, `crates/engine-jobs/tests/counters.rs` (7 integration tests) plus one unit test.

**Evidence:** one-worker pool where the only worker waits on 8 children and on a helped handle finishes within the 5 s guard (helped >= 1); counter zero after completed, panicked, cancelled and queue-dropped jobs; paused pool resolves by helping; `map` order holds when earlier items finish last; a panicking item is `None` and stats count it. Existing 8 scheduler tests unchanged.

**Deviations:** none. Scope borrowing closures were left out (would need unsafe).
