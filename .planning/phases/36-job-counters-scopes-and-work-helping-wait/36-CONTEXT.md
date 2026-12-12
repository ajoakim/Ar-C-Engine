# Phase 36: Job counters, scopes and work-helping wait - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 36, REQUIREMENTS JOB-01..04, `.planning/research/engine-architecture-review.md` section 3.3, ADR-0008, project-conventions.

<domain>
## Phase Boundary
`engine-jobs` only (plus the SDK re-export line and docs). Today `JobHandle::wait` blocks the calling thread on a channel, so a job that waits for children on a small pool can deadlock, and there is no join primitive for a group of jobs.
</domain>

<decisions>
## Implementation Decisions
- **Counter.** `JobCounter` = `Arc` of a `Mutex<usize>` plus `Condvar`. A guard owned by the queued entry decrements on drop, so completion, cancellation, panic and a dropped-unrun entry all count exactly once (no manual bookkeeping at the call sites).
- **Helping wait.** `JobSystem::help_one()` pops the highest-priority queued job and runs it on the calling thread (same run function as workers). `wait_counter` loops: counter zero returns, else help one, else park on the counter's condvar for at most 1 ms (a job submitted by another job can appear without a wake-up for this waiter; polling bound, not a spin). Helping ignores `pause` (a paused pool would otherwise hang the waiter); documented. Limit: a helped job can be long and unrelated to the counter; recorded.
- **`JobHandle::wait_helping(self, &JobSystem)`** uses the same loop on the handle's channel (`try_status` then help, then 1 ms `recv_timeout`).
- **Ordered fan-out.** `map(priority, Vec<T>, Fn(T)->R)` with `'static` closures (no unsafe lifetime erasure; borrowed-data scopes are a later step if a caller needs them), results into per-index slots, so the output order is the input order regardless of completion order (ADR-0008 stable-key rule).
- **Stats.** Five relaxed atomics in `Shared` (submitted, completed, cancelled, panicked, helped); `stats()` returns a `Copy` struct. The existing `trace_span!("job")` gains a `helped` field. No wall clock is read (project-conventions: `Instant` only in telemetry/bench files).
- **Thread budget vs rayon.** Policy only, no code: default workers stay cores minus one; a caller that also uses rayon inside a job sets workers lower or builds a rayon pool of the remainder; documented in ADR-0051.
- **No new dependencies.** std plus the existing crossbeam-channel.
</decisions>
