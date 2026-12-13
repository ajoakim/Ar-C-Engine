# Phase 68 verification

- FRC-01: `cue.rs` tests (`power_for_speed_inverts_speed`, limits), `tests/live.rs::the_power_meter_and_readout_follow_the_power` measures the coarse and fine rates (0.05 and 0.005 over 0.1 s).
- FRC-02: `cue.rs::a_pull_back_sets_the_power_and_a_cancel_or_click_keeps_the_rules`, `tests/live.rs::a_mouse_pull_back_sets_the_power_and_the_release_shoots` (aim unchanged during the pull, right button cancels, release shoots with the pulled power).
- FRC-03: `cue.rs::the_meter_fill_covers_zero_to_power_in_zones`; `live_power_020/065/100.png` rendered offscreen and inspected.
