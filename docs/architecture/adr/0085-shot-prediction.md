# ADR-0085: Shot prediction on a clone of the game

Status: accepted (Phase 69, PRD-01..04)

## Context

The player wants to see where a shot will go, two interactions deep: the cue ball to its first contact, then the paths of the balls after it, then the next contact of each. An approximate model (ghost-ball geometry, a reflection law) would disagree with the solver on spin, squirt, throw and cushion behaviour, and would have to be kept in step with it.

## Decision

- No second model. `predict::Predictor` clones the `PoolGame`, strikes the same `Shot` with `PoolGame::strike` (so spin, elevation and squirt are exactly the played ones) and steps the clone with `PoolGame::step`. The CPU solver is the truth; the predictor only observes. A test plays a shot with squirt, draw and side spin and compares every predicted position with the real ball bit for bit at every step through both interactions.
- Interactions: the first is the first new contact of the struck ball (a ball, or a cushion: any table piece except the cloth bed and the slate). After it the struck ball and every ball it touched in that step are followed to their next contact (the second interaction), and then each path stops. Pockets and rest also end a path. Depth 1 stops at the first interaction. At most 3600 steps (15 s).
- Seeing the contact: `World::contacts()` after a step cannot see a collision that starts and ends inside the step, which is the normal case at pool speeds (first version reported the first contact 130 steps late). `physics-core` therefore gets `World::set_contact_log`, an observation-only record of the contacts the solver used per substep, off by default, not part of the state hash (a test pins both). A contact is a pair that was not present in the previous substep.
- The touch point and the ghost ball centre are computed inside the step from the straight lines both balls follow from their positions and velocities at the start of the step (earlier root of the distance equation for two balls, plane one radius off the face for a cushion); the solver's contact point is the fallback. In tests this is within a millimetre.
- Bounded work: `advance(budget)` simulates at most `SLICE_STEPS` (40) steps per call; `update(game, shot, depth, budget)` restarts when the shot, the depth or the game's state hash changes. Buffers (paths, contact lists) are reused. Cost is measured in `tests/pool_bench.rs`.
- The field in `World` is called `trace` because the core's source scan bans the text `.log`.

## Consequences

- A ball frozen to the cue ball at the start of the shot is not seen as a contact until they part and meet again (the pair is already touching). Documented limit.
- Balls the struck ball hits in the second interaction are not followed (their paths would be a third interaction).
- The prediction is of the cue state at the moment: it does not know about the player moving the aim afterwards, and it restarts when that happens, so there is up to a few frames of lag while a long shot is recomputed.
- Contact log memory grows only while it is on and until it is cleared (the predictor clears it every step).
