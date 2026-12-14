# ADR-0095: First contact record and the wrong-ball-first foul

Status: accepted (Phase 78, FST-01..03)

## Context

ADR-0090 left the scripted pool rules without a foul for hitting the wrong ball first: nothing told the script which ball the cue ball touched first. The existing contact log keeps every used contact per substep, which is far more than a rule needs and costs memory while it is on.

## Decision

- `physics_core::World::set_first_contact(true)` (default off) keeps, per body, the first dynamic body it touched since `clear_first_contacts`; `first_contact(id)` reads it. A touch is a contact the solver used with no gap left (`depth > -1e-8`, the solver's own touching threshold); a body that only came near another does not count and scenery (static bodies) never does. When one substep brings several touches, pairs are visited in id order. The record is not in `state_hash` and does not change the step; a test steps a world with and without it and compares hashes.
- `PlaySession` turns it on, clears it at each strike and offers `first_hit()` (the index of the first ball the cue ball touched). The scripted pool report gains `first_hit` (ball number, -1 for none).
- `pool.rhai`: no contact, or a first ball that is not the shooter's group (the eight only once seven of the own group are potted; before groups are known any ball but the eight), is a foul: the other player has the cue ball in hand, like a scratch. The eight ball and group rules otherwise as before.

## Alternatives Considered

- Reading the contact log from the script: heavier, and a script would re-implement "first".
- A record of every body pair: not needed for a rule and grows with the table.

## Consequences

- No existing trace or golden changes because of the record (observation only); the phase 77 solver change is what moved goldens.
- A ball already touching the cue ball is counted from the first substep (a frozen ball is "hit"); there is no push-out, safety or cushion-after-contact rule.
- A shot that hits nothing is a foul, as in the real game; the older test that expected a plain turn change for a miss now expects ball in hand.

## Evidence

`physics-core/tests/world.rs` (record names the first ball, ignores the floor and a miss, clears, same hash), `apps/scripted-demos/tests/pool.rs` (right ball, wrong group, the eight, a miss; the record does not change the trace).
