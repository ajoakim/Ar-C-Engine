# ADR-0110: Village camera tour and live window

Status: accepted (Phase 95, VIL-11, VIL-12)

## Context

A visitor should see the whole village without flying: streets, the tavern interior, the game room and the mill, in one pass, and be able to fly freely instead.

## Decision

- `tour.rs`: keyframes in RON (`t`, `eye`, `target`, `tavern` for numbers in the tavern's frame), validated on load (two or more keys, strictly increasing finite times, unknown fields refused). `Tour::at(t)` is a pure function: a straight path between neighbouring keys eased in and out, repeating or holding the last key. A straight path cannot overshoot through a wall or the ground, which a spline through far-apart keys did in the first version (a test caught it).
- `--tour <file.ron>` makes the camera follow the tour in the window and headless writes a picture at every key time. `assets/tour.ron` runs 50 s; the tavern game script is timed to it (tankard at 25 s, ball at 26 s, pins hit about 27 s).
- `--live` opens the window (`run_app`) with the fly camera (WASD, right mouse, Shift, Esc); with `--tour` the fly camera is off.

## Not done

- No collision against walls for the fly camera, no tour editor, no recording of a video (frames only), no time scrubbing in the window, the live window was only opened by the tests through the same `App`, not interacted with in this run.

## Consequences

The tour file is data; a new tour needs no code. Keys are placed by hand, so a changed layout needs the keys re-checked by looking at the pictures.
