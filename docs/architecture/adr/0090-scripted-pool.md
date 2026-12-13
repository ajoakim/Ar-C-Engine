# ADR-0090: A pool game whose rules are a script

Status: accepted (Phase 73, PLS-01..04)

## Context

The pool game of v1.11 to v1.13 has its rules in Rust: `PlaySession::tick` puts the cue ball in hand after a scratch and nothing knows about turns or groups. The user asked for scripting that drives the engine, shown by a pool script that racks, plays a shot sequence and runs a rule check (scratch detection, turn logic) in place of hard-coded game logic, with hot reload while the window runs and a session that still replays bit for bit.

## Decision

- Hand-over of the rules: `PlaySession::set_external_rules(true)` stops `tick` from deciding about the cue ball (a shot that comes to rest leaves the session aiming whatever happened), `give_ball_in_hand` is the one call the rules make, `reseed` racks again from a seed and `fire` does nothing while the cue ball is pocketed. With the flag off (the default) the Rust behaviour is exactly as before; a test runs the same scratch both ways and gets the same ball-in-hand spot.
- Snapshot and commands: the window owns the session, so the host never touches it. Before each script call `PoolScripting` copies what the script may read into a snapshot (a clone of the game: ball numbers and positions, pocketed flags, the cue ball, the phase, the pockets, `placeable`), the script's changes are queued as `PoolCmd`s (aim at a point, power, strike offset, shoot, place the cue ball, ball in hand, rack, status text, autoplay) and applied to the session only after the call returned `Ok`. Arguments are checked when the script calls (a placement the table refuses, shooting while the balls roll), and a request the session refuses later is recorded in `refused`, never silent.
- Entry points: `on_init()`, `on_shot_end(report)` (`pocketed` numbers, `cue_pocketed`, shot number; called when a shot has come to rest, found by the shot count so it does not depend on how many ticks a frame takes), `on_ready()` (only with `autoplay`: aim, set power, shoot or place), `on_reload()`. `assets/scripts/pool.rhai` holds a two-player rule set (scratch means a foul, ball in hand and the turn passes; a pot of the own group keeps the turn and the first legal pot assigns solids and stripes; a miss passes the turn; the eight ball ends the game) and a nearest-ball autoplayer; it uses `+ - * /` and `sqrt` only.
- Replay: a scripted session is an ordinary `Replay`: the script's strikes are `Shot` data recorded by `PlaySession`, so `pool_demo --verify` and `scripted_pool --verify` reproduce it with no new format. A hot reload needs no entry in the trace: the trace holds the inputs (the shots), not the script, so a trace made across a reload verifies like any other.
- Window: `ScriptedLive` wraps `PhysicsLive`, drives the script once per frame after the window's update and adds the script's file, status and any error to the title (`SCRIPT ERROR: file:line: ...`). The script file is polled every 30 frames by modified time and size, recompiled on a change, and a broken edit leaves the old rules running (ADR-0087).
- Entry points of the example: `scripted_pool` plays a headless sequence (`--shots`) and writes a picture and, with `--record`, the trace; `--live` opens the window (the player aims with the mouse, the script keeps the rules), `--live --autoplay` lets the script play too.

## Alternatives Considered

- Letting the script reach into `PlaySession` through the host: would need the window to share its session through a cell and would make a frame's borrow order a hazard.
- A new trace format with the script's decisions: the decisions already are `Shot`s.
- Rules in Rust behind a trait: it would not be a script, and the user asked for the script.

## Consequences

- The default window and every existing test keep the Rust rules.
- Without a first-contact record the rule set cannot call a foul for hitting the wrong ball first; that needs the contact log and is left for a later rule set.

## Evidence

`apps/scripted-demos/tests/pool.rs`: a six-shot scripted sequence, its trace verified through RON and repeated (golden final hash `0xe98d0d3821f1de11` over 6432 steps), the scratch found by the script (ball in hand on the head spot, turn passed, status text) next to the Rust rule on the same scene, a pot assigning groups, misses passing the turn, a runaway rule stopped with nothing applied and a fix hot reloaded, refused requests reported. `tests/live.rs`: in the window on the software adapter the script plays a shot, its file is edited, and the next shot starts with the new rule's ball in hand; a broken edit is reported with its line in the title.
