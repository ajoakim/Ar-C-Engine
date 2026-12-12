# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-11
**Milestone:** v1.7 Engine foundations (SHIPPED 2026-12-11, archive: milestones/v1.7-REQUIREMENTS.md)
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: general-purpose engine crates only (`engine-jobs`, `engine-core`, `engine-platform`, `engine-sdk`, `engine-diagnostics`, `debug-ui`); nothing here names planets, terrain or a graphics API in `engine-core`; no ECS, physics, scripting, editor or new heavy dependency (HLD 22.4); simple measurable implementations with tests first-class; every new flag or environment variable is named in `docs/sdk-usage.md`; existing goldens and descent benchmarks stay unchanged. Archive of v1.6: `milestones/v1.6-REQUIREMENTS.md`.

Scope note: the architecture review items promoted here are 999.21 (typed events first slice), 999.22, 999.23, 999.32 and 999.33. 999.20 (clock and fixed-step timeline) is already shipped as ADR-0030 and needs no phase. Gamepad device backends (an external input crate), Tracy export and a web target stay deferred.

## v1.7 Requirements

### JOB: Job counters, scopes and a helping wait (Phase 36, backlog 999.22)
- [x] **JOB-01**: A `JobCounter` join counter and `JobSystem::submit_counted` track a group of jobs; the count is decremented exactly once per job whether it completes, is cancelled, panics, or is dropped unrun
- [x] **JOB-02**: A work-helping wait (`JobSystem::wait_counter`, `JobHandle::wait_helping`) runs queued jobs on the calling thread while waiting, so a job on a one-worker pool can wait for its children without deadlock (tested with a timeout)
- [x] **JOB-03**: `JobSystem::map` fans a vector out as jobs and returns the results in input order (stable-key rule, ADR-0008); a panicked or cancelled item yields `None`
- [x] **JOB-04**: `JobSystem::stats` reports submitted, completed, cancelled, panicked and helped job counts; the per-job trace span records priority and whether it was helped; ADR-0051 records the helping policy, the thread-budget rule against rayon and the limits; the SDK re-exports the new types; `docs/sdk-usage.md` and `docs/limitations.md` are updated

### EVT: Typed events and update stages (Phase 37, backlog 999.21 first slice)
- [x] **EVT-01**: A typed double-buffered `EventQueue<T>` value type in `engine-core` (send this frame, read last frame's and this frame's events, swap once per frame), no string keys and no callbacks
- [x] **EVT-02**: A declared stage order (input, pre-simulation, simulation, post-simulation, extract, render) and the last-frame-read rule are written in the SDK docs and an ADR, and `Runtime` exposes the stage a callback runs in without changing `App::update` behaviour
- [x] **EVT-03**: A game-shaped benchmark (many entities, per-frame events) records the cost of the queue and the world update as input to the ADR-0017 follow-up

### ACT: Input actions (Phase 38, backlog 999.23)
- [x] **ACT-01**: An `ActionMap` in the SDK maps named actions and axes to bindings (key, mouse button, gamepad button and axis as plain enums, chords) with contexts, and consumes raw platform events without exposing winit
- [x] **ACT-02**: Dead zones, per-action rebinding and ron (de)serialisation of the map; invalid files give a typed error
- [x] **ACT-03**: The flight example drives its movement through an action map with unchanged default key bindings; gamepad events can be fed as plain values (no device backend in this milestone)

### CRASH: Panic hook, crash report and CPU memory accounting (Phase 39, backlog 999.32)
- [x] **CRASH-01**: A panic hook (installed by the SDK runtime, opt-out) writes a crash report file with the message, location, backtrace flag state, recent log lines, last frame stats and adapter info
- [ ] **CRASH-02**: Per-subsystem CPU memory counters in `engine-diagnostics` (named byte counters fed by assets, streaming and jobs) are shown in the overlay snapshot
- [x] **CRASH-03**: The written error policy (library errors with `thiserror`, panics only for bugs) is in the docs and a per-frame allocation measurement is recorded before any arena

### SPAN: Hierarchical profiler panel (Phase 40, backlog 999.33)
- [x] **SPAN-01**: A span ring in `engine-diagnostics` records named begin and end times per thread with a fixed capacity, off the hot path when disabled
- [ ] **SPAN-02**: Jobs, streaming and render passes emit spans; `debug-ui` shows a timeline panel of the last frames
- [x] **SPAN-03**: A bench or test shows the ring costs under a stated budget per span when enabled and nothing when disabled

## Future Requirements

- Gamepad device backend (external crate), text input, Tracy and puffin export, runtime variables and console (999.31), shader hot reload (999.26), scene file format (999.30), collision trait (999.24)
- GPU debt carried from v1.6: 999.36, GRAPH-02, PROF-01, AO-01, VOL-02, sky-view table, hex kernels, 999.34

## Out of Scope

| Feature | Reason |
|---------|--------|
| ECS, scheduler framework, physics, scripting, editor | Remain out of scope; ADR-0017 |
| Async runtime (tokio) | CPU-bound prioritised jobs on threads (stack decision) |
| New GPU paths | v1.7 is CPU-side runtime foundation |
| Planetary-specific work | Core must stay general; planetary app only consumes the new APIs |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| JOB-01 to JOB-04 | Phase 36 | Complete |
| EVT-01 to EVT-03 | Phase 37 | Complete |
| ACT-01 to ACT-03 | Phase 38 | Complete |
| CRASH-01, CRASH-03 | Phase 39 | Complete |
| CRASH-02 | Phase 39 | Partial (assets and streaming counters; no jobs counter) |
| SPAN-01, SPAN-03 | Phase 40 | Complete |
| SPAN-02 | Phase 40 | Partial (jobs, streaming and frame stages; render passes only under `submit`) |

**Coverage:** 16 requirements, each mapped to exactly one phase.

**Shipped 2026-12-11:** 14 satisfied, 2 partial (CRASH-02, SPAN-02); see milestones/v1.7-MILESTONE-AUDIT.md.
