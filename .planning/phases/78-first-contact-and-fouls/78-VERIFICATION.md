# Phase 78 verification

- FST-01: `physics-core/tests/world.rs::the_first_contact_record_names...`.
- FST-02/03: `scripted-demos/tests/pool.rs` (`the_first_ball_the_cue_ball_touches_decides_a_foul`, `the_first_contact_record_does_not_change_the_trace`, the updated miss test); `physics-demo` goldens are the phase 77 ones (the record does not enter the hash).
- Limits: a ball already touching the cue ball counts as hit from the first substep; no push-out, no safety rules, no cushion-after-contact rule.
