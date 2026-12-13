# Phase 72 verification

- HST-01: `an_app_may_use_two_families_but_nothing_may_use_an_app_r7` (xtask), `cargo xtask check-deps` ok.
- HST-02: `tests/scene.rs` (`queries_vars_entities_and_input_reach_the_script`, `the_host_refuses_what_a_script_may_not_do`).
- HST-03: `physics-core/tests/surface_state.rs`; `physics-demo` `replay`, `pool_gate`, `pool` and `physics-core` `world` (200-body golden) unchanged and green.
- HST-04: `the_scene_script_spawns_removes_and_follows_and_the_run_is_reproducible` (golden `0xee1ea7a17883f974`), `the_trace_of_a_scripted_run_replays_without_the_script_bit_for_bit`; picture `target/scratch/scene_sheet.png` inspected (balls fall on the table and pile up, thrown balls cross it).
