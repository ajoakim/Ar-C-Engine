# Phase 66 verification

- AIM-01 CueState: `cue.rs` unit tests (rotation, aim at point, power and offset limits, every state makes an accepted `Shot`, pose against the physics lever arm).
- AIM-02 window input: `tests/live.rs` drives cursor, Up, D and Space. `--aim` works without `--live` (it is its own window mode).
- AIM-03 cue drawn: `docs/images/physics/pool/live_aim.png` inspected.
- AIM-04 ball in hand: `tests/pool.rs` (`place_ball`, `Shot.place`), `play.rs` scratch test, `live_inhand.png` inspected.
- AIM-05 session replay: `play.rs` tests and `tests/live.rs` verify the file the window wrote.
- AIM-06 squirt: `tests/pool.rs` closed form; golden traces unchanged (`tests/replay.rs`, `tests/pool_gate.rs` pass).
