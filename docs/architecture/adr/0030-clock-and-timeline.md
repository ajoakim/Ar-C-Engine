# ADR-0030: Clock and timeline

- Status: proposed
- Date: 2026-12-01
- Requirement/Phase: quick task 20261201-engine-clock-timeline (architecture review: cheapest top-priority gap)

## Context

The frame loop passed the raw platform delta straight to `App::update` and `Engine::tick`. There was no clamp (a breakpoint resume or a window drag gave one enormous step), no fixed-step accumulator, no pause or single-step, and no distinction between real time and game time. Each app that needed one of these grew its own accumulator of `dt`.

## Decision

1. **`engine_core::Timeline`** (module `time`, general core, no planetary notion). Inputs are raw real deltas; it never reads a clock, so it is deterministic and replayable. Outputs per frame (`FrameTime`): clamped real delta, game delta, fixed ticks due, interpolation alpha in `[0, 1)`, and paused, stepped and clamped flags. Monotonic counters: `real_time`, `game_time`, `frame_index`, `fixed_tick_index`.
2. **Integer nanoseconds** for all accumulated time and the fixed-step accumulator, so a long run never drifts and tick counts are exact (tested over an hour at 144 Hz against a 60 Hz step). The `f64` seconds given to apps come from the same clamped delta; at time scale 1 they are the input bit for bit.
3. **Clamp.** Raw deltas above `max_dt` (default 0.25 s) are clamped, not dropped. Non-finite and negative deltas count as 0.
4. **Time scale and pause.** `time_scale` multiplies the game delta (0 freezes game time, bounded to 1e6). Pause makes the game delta 0 while real time keeps running; `request_step` while paused advances game time by exactly one step (the fixed step if configured, else 16.67 ms) and yields exactly one fixed tick.
5. **Fixed step (optional).** `fixed_step_ns` set gives 0..N fixed ticks per frame from the game delta, capped at `max_fixed_per_frame` (default 16); the excess is dropped and counted (`dropped_ns`) so that game time always equals ticks times step plus leftover plus dropped (property-tested).
6. **Serialisable.** `Timeline` derives serde; a replay restores it and replays recorded deltas through `advance_ns`. A `TimeSource` trait and a `ScriptedClock` fake feed scripted deltas to tests. Real wall-clock reads stay where they were (the platform loop, the telemetry module, `engine_sdk::unix_time_seconds`); the timeline adds none.
7. **Integration.** `SceneState::timeline` is advanced once per frame by `Runtime::frame_with`, before `App::update`. `App::update(dt, scene)` is unchanged: `dt` is now the game delta, and the same value drives `Engine::tick`. Apps read fixed ticks, alpha and the paused flag from `scene.timeline.last()`, and pause, step or rescale through `scene.timeline` (usually from `App::input`) or `Runtime::timeline_mut`. The default configuration (scale 1, not paused, clamp 0.25 s) leaves every dt at or below the clamp bit-identical, so goldens, descent benchmarks and replays do not change. The debug overlay keeps the raw real delta.
8. **Planetary app.** Its simulation time, and so the ephemeris UTC advance, the cloud animation and free-flight smoothing, follow the game delta. `--time-scale` keeps its meaning (sky seconds per second of simulation time) and composes with the timeline. In the flight example P pauses and resumes and the period key steps one frame while paused; a paused replay holds its pose and a step advances it by one recorded frame. Streaming and terrain code read no new clock in the per-frame path.

## Consequences

- A hitch longer than 0.25 s now advances the simulation by 0.25 s only; flight and sky lose that wall time. This is the intended protection.
- Pausing stops simulated motion but not streaming, selection or rendering, so the frame still refines to its current view.
- With a fixed step set, `App::update` is still called once per frame; the app decides what to do with `fixed_ticks` and `alpha`. No fixed-update callback was added (no current use).
- Recorded flight paths store simulation time as before; nothing new is recorded. A pause during recording leaves a plateau in `t`, which replays as a hold.
- The accumulator test uses a fixed-seed generator rather than a property-testing crate to avoid a new dependency.
