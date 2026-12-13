# Phase 66 verification

- AIM-01 aim by mouse and keys: `tests/live.rs` (cursor to aim, arrow and A/D keys).
- AIM-02 power and spin: `cue.rs` tests, window test.
- AIM-03 cue drawn: `live_aim.png` inspected.
- AIM-04 session replayable: `play.rs` tests, `tests/live.rs` verifies the written file.
- AIM-05 ball in hand: `tests/pool.rs`, `play.rs` scratch test.
- AIM-06 squirt: `tests/pool.rs` closed form; goldens unchanged.
