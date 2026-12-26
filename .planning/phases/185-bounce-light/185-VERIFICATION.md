# Phase 185 verification

- `engine-render` unit tests (`bounce::tests`, `probe::tests`), `gpu_lighting` (both probe tests, hardware adapter), village `bounce::tests` and `the_culled_village_takes_bounce_light_into_the_shade_and_it_varies_across_the_picture` (`scripts/village-shards.sh check`: 15 tests in exactly one shard).
- Pictures: square and street-eye with `--bounce 0`, 1 and 2 at sun 38, and a difference image of the street.
