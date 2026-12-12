# Phase 37: Typed events and update stages - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 37, REQUIREMENTS EVT-01..03, backlog 999.21, `.planning/research/engine-architecture-review.md` section 3.2, ADR-0017, ADR-0030, ADR-0051, project-conventions.

<domain>
## Phase Boundary
`engine-core` (new `events` module), `engine-sdk` (`SceneState` fields, `Runtime` stage tracking), docs and one benchmark test. Typed per-entity data (the rest of 999.21) stays backlog. `App::update` signature and behaviour do not change.
</domain>

<decisions>
## Implementation Decisions
- **`EventQueue<T>`.** Two `Vec<T>` (previous, current) plus a monotonic id base. `send`, `iter_previous`, `iter_current`, `iter_all`, `swap` (previous dropped, current becomes previous, buffer reused). No string keys, no callbacks, no `Send` bounds.
- **Delivery once.** `EventCursor` (a monotonic id) with `read(&mut cursor)`: a reader that reads at least once per frame sees every event exactly once, while `iter_all` shows an event in two consecutive frames (current, then previous). A reader that skips a whole frame loses events; the cursor reports the count (`missed`). This is the documented last-frame-read rule.
- **`Events` registry.** `TypeId` map of boxed queues, get-or-create `queue_mut::<T>()`, `swap()` swaps all. `T: Clone + 'static` so `SceneState` keeps `Clone`; `Debug` prints queue count. Needed so the runtime can swap once per frame without knowing the types.
- **`UpdateStage`.** `Input, PreSimulation, Simulation, PostSimulation, Extract, Render` with `ALL`, `index`, `name`. Runtime mapping: `handle_input` is Input; timeline advance is PreSimulation; `App::update` is Simulation; `Engine::tick` and `App::gpu_frame` are PostSimulation; extraction and packet building are Extract; the `before_submit` hook, submit and timings are Render. `SceneState::stage` is set by the runtime before each callback and `Runtime::stage()` reads it; outside a frame it is Input.
- **Swap point.** Once per frame at the end of `frame_with` on every exit path (early Exit, empty target, error), so events sent by input handlers before the frame and by every stage are "this frame" during that frame and "last frame" in the next.
- **Benchmark.** `engine-sdk/tests/events_bench.rs` (file name allows `Instant`): N entities updated per frame in `World` plus a stream of events, timing the queue (send, read, swap) separately from the world update; informational numbers recorded in VERIFICATION, no timing gate. Feeds the ADR-0017 follow-up: the queue is a small share of the world update.
- **ADR-0052** records stage order, last-frame-read rule, the swap point and limits. No new dependencies, no ECS, no unsafe.
</decisions>
