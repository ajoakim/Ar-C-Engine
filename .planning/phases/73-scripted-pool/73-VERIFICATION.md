# Phase 73 verification

- PLS-01: `tests/pool.rs` `the_script_racks_plays_a_sequence_and_the_session_replays_bit_for_bit` (golden `0xe98d0d3821f1de11`, 6432 steps, RON round trip, repeat); `scripted_pool --shots 3 --record f` then `scripted_pool --verify f` reproduces 6432 steps; picture `target/scratch/pool/pool_scripted_end.png` looked at (broken rack spread over the cloth, balls resting, cue ball placed).
- PLS-02: `a_scratch_is_found_by_the_script_which_gives_ball_in_hand_and_the_turn` (with the Rust rule on the same scene as control), `a_pot_keeps_the_turn_and_assigns_the_group...`, `a_miss_passes_the_turn...`.
- PLS-03: `tests/live.rs` edits the script file while the window runs on the software adapter; the next shot starts with the new rule's placement. CI step "Verify scripted pool window" with `ARC_REQUIRE_ADAPTER`.
- PLS-04: `a_runaway_rule_is_stopped_the_session_goes_on_and_a_fix_is_hot_reloaded`; the window test shows `SCRIPT ERROR` with `pool.rhai:2` in the title after a broken edit.
