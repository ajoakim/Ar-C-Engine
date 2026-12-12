---
phase: 38
name: Input actions
validated: 2026-12-12
status: validated
---

# Phase 38 validation

Every test named below was checked to exist in the tree on 2026-12-12; the crates' test suites were re-run in Phase 51 (see STATE.md for the gate). "Verified" means a named automated test or reading of the named document supports the requirement; it does not mean exhaustive.

| Requirement | Evidence | Status |
|---|---|---|
| ACT-01 | actions::tests edges_across_frames, tap_within_one_frame_keeps_both_edges, chord_needs_all_bindings, keys_axis_and_unknown_action, pad_button_and_inactive_context, focus_loss_releases_everything | verified |
| ACT-02 | dead_zone_below_at_above, rebind_moves_the_key, rebind_errors_leave_map_unchanged, ron_round_trip_and_typed_errors | verified |
| ACT-03 | planetary-app tests/free_flight.rs scripted_trace_is_bit_stable, rebound_key_flies_and_old_key_does_not; conventional-3d tests/fly_camera.rs fly_rebound_key_moves_and_old_key_does_not and the other fly_* tests | verified |

## Gaps

No gamepad device backend. Action count per file is bounded only by the 1 MiB text cap; per-event re-evaluation cost for a huge map was not measured.

Review findings and their fixes: 38-REVIEW.md.
