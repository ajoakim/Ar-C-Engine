# Quick: engine clock and timeline

Architecture review gap: no dt clamp, no fixed-step accumulator, no pause or single-step, no
separate game time and real time.

Plan
1. `engine_core::Timeline` (integer nanoseconds, clamp, time scale, pause, single-step, optional
   fixed step with alpha, counters, serde, `TimeSource` and `ScriptedClock`) with unit tests and a
   conservation property test.
2. `SceneState::timeline`, advanced once per frame by `Runtime::frame_with`; `App::update` unchanged
   and receives the game delta. Default configuration bit-identical.
3. Planetary app: P pause, period single-step, paused replay holds; simulation time (sky, clouds,
   flight) follows the game delta. `KeyCode::P` and `KeyCode::Period` in the platform crate.
4. ADR-0030, ADR index, sdk-usage and planetary-app README.
5. Gates: fmt, clippy, workspace tests, xtask, deny, check-deps, check-canary, mesh ratio, strict
   descent gates.
