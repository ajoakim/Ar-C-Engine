# ADR-0051: Job counters, helping wait and ordered map

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: JOB-01 to JOB-04 / v1.7 Phase 36
- Related: ADR-0008 (stable order), ADR-0017 (no ECS), `.planning/research/engine-architecture-review.md` section 3.3

## Context

`JobHandle::wait` blocks its thread on a channel. A job that submits children and waits for them can starve or deadlock a small pool (a one-worker pool always does), and there was no way to join a group of jobs or to read job counts.

## Decision

1. **`JobCounter`** counts outstanding jobs. A guard owned by the queued entry decrements on drop, so a completed, cancelled, panicked or discarded job is counted exactly once without bookkeeping at call sites. `JobSystem::submit_counted` attaches it.
2. **Helping wait.** `JobSystem::help_one` pops the highest-priority queued job and runs it on the caller through the same run function as the workers. `wait_counter` and `JobHandle::wait_helping` loop: done, else help one job, else park for at most 1 ms (a job submitted from another job can appear without a wake-up for this waiter). Helping ignores `pause`, otherwise a paused pool would hang the waiter.
3. **`map`** submits one counted job per item with `'static` closures and writes results into per-index slots, so the output order equals the input order whatever the completion order (ADR-0008). A panicked or cancelled item yields `None`. No unsafe lifetime erasure: a scope that borrows local data is deferred until a caller needs it.
4. **`stats()`** returns relaxed atomic counts (submitted, completed, cancelled, panicked, helped); the `job` trace span carries `helped`. No clock is read.
5. **Thread budget (policy only).** The default is cores minus one workers. Code that also uses rayon inside jobs lowers `workers` by the rayon thread count (or builds a rayon pool of the remainder). Nothing enforces it.

## Consequences

- Existing `submit`, `wait` and queue behaviour are unchanged (all earlier scheduler tests pass untouched).
- A helped job can be long and unrelated, which delays the waiter; accepted for P0 (helping only the waiter's own group would need per-group queues).
- No dependency edges between jobs: a counter joins a group, continuation closures cover chains.
- Cost: one mutex lock per counted submit and finish; relaxed atomics for stats.
