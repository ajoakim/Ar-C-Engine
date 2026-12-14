# Phase 74 verification

- MAT-01: `physics-materials/tests/materials.rs` `the_starter_library_loads_round_trips_and_combines_pairs`, `bad_files_are_refused_with_a_reason`; one `surfaces.ron` gives the pair table and the render `Material` (`state_changes_the_grip_and_the_look_together`).
- MAT-02: `state_changes_the_grip_and_the_look_together` (monotone sweep), `rolling_resistance_costs_energy_that_wears_and_heats_the_body` (wear = rate x lost energy within 3 per cent), `a_zone_wets_and_heats...`, `a_wet_body_slides_farther...` (Coulomb within 6 per cent, bit identical repeat).
- MAT-03: `tests/render.rs`; `material_demo --scene sheet` picture `target/scratch/mat/material_sheet.png` inspected (8 surfaces x dry, wet, worn, hot, burnt).
