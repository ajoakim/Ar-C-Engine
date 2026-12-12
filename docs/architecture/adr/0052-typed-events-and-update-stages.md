# ADR-0052: Typed events and update stage order

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: EVT-01 to EVT-03 / v1.7 Phase 37 (backlog 999.21, first slice)
- Related: ADR-0017 (no ECS), ADR-0030 (timeline), ADR-0051 (jobs), `.planning/research/engine-architecture-review.md` section 3.2

## Context

`App::update` was the only extension point and nothing said in which order the engine runs its parts or how one part tells another that something happened. Apps grew ad hoc flags and vectors on `SceneState`. Before adopters depend on `App::update`, the order and a typed way to pass per-frame events are fixed.

## Decision

1. **`EventQueue<T>`** (`engine-core`) is a double-buffered queue of a plain value type: `send`, `iter_previous`, `iter_current`, `iter_all`, `swap`. No string keys, no callbacks, no trait bound beyond `Clone` in the registry.
2. **Last-frame-read rule.** An event sent in frame N is in "current" during N and in "previous" during N+1, and is gone after the second swap. `iter_all` therefore shows an event in two consecutive frames. A reader that wants each event exactly once keeps an `EventCursor` and calls `read` at least once per frame; a reader that skips more than a frame loses events, and `EventCursor::missed` counts them.
3. **`Events`** is a `TypeId`-keyed registry of queues, held in `SceneState::events`, created on first use. The runtime swaps all queues once per frame.
4. **Stage order** (`UpdateStage`): input, pre-simulation, simulation, post-simulation, extract, render. The runtime maps them to `handle_input` (input), timeline advance (pre-simulation), `App::update` (simulation), `Engine::tick` and `App::gpu_frame` (post-simulation), extraction (extract), pass build, `before_submit` and submit (render). `SceneState::stage` is set before each callback and `Runtime::stage()` reads it; between frames it is `Input`. `App::update(dt, scene)` is unchanged.
5. **Swap point.** At the end of `frame_with`, on every exit path (app exit, empty target, error). Input events delivered before the frame are therefore "this frame" for that frame.
6. **Cost (EVT-03).** `crates/engine-sdk/tests/events_bench.rs`, release build on the dev machine: 20 000 entities moved and re-transformed per frame cost about 89 ns per entity (1.8 ms per frame); 2 000 events per frame through send, cursor read and swap cost about 12 ns per event (0.02 ms per frame), around 1 percent of the world update. The queue is not a frame cost to worry about, and the world update still sits at the ADR-0017 revisit threshold (a) only above about 4e4 to 5e4 entities; this measurement supports keeping `World`.

## Consequences

- Single-threaded: queues are read and written by the thread that runs the frame; jobs hand results back through the job system, not these queues.
- No ordering guarantee between different event types, only send order within a type.
- Stages are labels the runtime tracks, not a scheduler: the app still decides what to run in `update`. Adding a callback per stage is deferred until an app needs one.
- Typed per-entity data (the rest of 999.21) is not part of this ADR.

## Amendment (Phase 51 review)

`EventQueue::cursor()` returns a cursor at the oldest buffered event; a `Default` cursor still counts everything dropped before it as missed, so a reader created late should take its cursor from the queue. Queues have no capacity bound: a host that sends events but never calls `frame` (so never swaps) grows them without limit (limitation, not capped).
