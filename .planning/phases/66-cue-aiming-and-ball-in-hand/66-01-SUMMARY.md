# 66-01 summary

Done (AIM-01..06, ADR-0082).

- `cue.rs` 6 tests, `play.rs` 4 tests, pool tests for squirt and placement, `tests/live.rs` drives the window with mouse, keys and Space on the software adapter, reads the session file the window wrote and verifies it.
- Looked at `docs/images/physics/pool/live_aim.png` (offscreen, software adapter): cue stick with chalked tip level behind the cue ball, dotted aim line, ring at the ghost ball at the head of the rack; the in-hand frame shows the cue ball with a ring, others scattered after the break. Seen flaws: the cue is thin at this distance and runs over the rail; no camera control.
