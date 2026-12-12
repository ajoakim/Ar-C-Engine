---
phase: 37
plan: 01
requirements-completed: [EVT-01, EVT-02]
---
# 37-01 summary: EventQueue, Events, UpdateStage, runtime wiring

**Built:** `engine-core/src/events.rs` (`EventQueue<T>`, `EventCursor`, `Events`, `UpdateStage`); `SceneState::{events, stage}`; `Runtime::stage()`; `frame_with` now wraps `run_stages` and swaps the queues once per frame on every exit path. SDK re-exports the four types.

**Evidence:** 6 unit tests (order, two-frame visibility, exactly-once cursor over 50 frames, send-after-read, skipped frames counted as missed, registry swap and clone); `tests/stages.rs` (stage order, 60 events from input/update/gpu_frame delivered once with none lost, early exit still swaps).

**Deviations:** none. `App::update` untouched.
