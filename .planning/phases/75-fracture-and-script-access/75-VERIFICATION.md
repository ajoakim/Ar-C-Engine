# Phase 75 verification

- FRG-01: `physics-materials/tests/materials.rs` `glass_breaks_under_a_hard_hit_and_not_under_a_soft_one`, `fracture_conserves_momentum_and_is_deterministic`, `a_ceramic_plate_splits_into_a_grid_of_shards`.
- FRG-02: `apps/scripted-demos/tests/materials.rs` (slide and fracture scripts with golden hashes, read back and refusals, replay without the script and its negative controls).
- FRG-03: `material_demo --scene slide` and `--scene fracture` pictures inspected (`target/scratch/mat/materials_slide.png`: wet wood darker than dry, felt darker green, hot steel orange cooling to pink; `materials_fracture.png`: the ball set down stays whole, two balls and the plate burst into shards).
