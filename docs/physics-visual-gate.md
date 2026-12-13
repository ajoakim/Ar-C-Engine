# Visual and replay gate for the pool scenes

The three shipped pool scenes (break, spin, pocket) are checked two ways by plain `cargo test`, so every CI job runs them (the `image-diff` job also runs the picture gate by name and uploads its artifacts). Decision record: ADR-0079; the model is `docs/visual-regression-gate.md` (ADR-0072).

## Replay traces (GAT-01)

`assets/pool/*.replay.ron` hold the inputs (table, seed, layout, shots), the rack order (body insertion order) and the world state hash after every step, plus who was pocketed where and when. `tests/replay.rs` replays the inputs and requires every hash to match bit for bit, and that a fresh recording equals the file. Negative controls (13): shot speed by 1e-9, aim, strike offset, elevation, nose height, pocket size, seed, a dropped shot, the layout, one flipped hash bit, a truncated trace, an extra step, a changed pocket record. Each must fail, and the errors name the step (`Diverged { step }`) or the rack order. `pool_demo --record f` and `--verify f` do the same from the command line.

## Pictures (GAT-02)

`tests/pool_gate.rs` renders each scene at a fixed step with the CPU ray tracer (320 x 180, no libm, no GPU, the same bits on every OS) and compares with `tests/golden/pool_<scene>.png`. Bound: at most 0.02 percent of the pixels over 2 levels, none over 24. Twelve negative controls must be rejected by the same bound: break speed, rack order (seed), back spin, aim; spin follow reduced, cloth friction, camera moved; pocket aim, hole size, rail height, a later moment, ball restitution. A failed comparison writes `target/image-diff/physics-gate-<scene>.png` (golden | actual | difference x 8).

## Regenerating

```
scripts/update-physics-goldens.sh
```

Rewrites the pictures and the traces and writes `target/image-diff/physics-contact-sheet.png` (old | new | difference x 8, one row per scene). Look at it before committing. Regenerate only when a scene is meant to change; a trace that no longer matches is a determinism bug until proven otherwise.

## Benches and allocations (GAT-03)

`physics-core/tests/step_bench.rs` (16 and 1,000 bodies) and `physics-demo/tests/pool_bench.rs` (the break) print step times; they assert nothing about speed. Typical release numbers on the dev machine: 16 balls about 30 us per busy step, 1,000 bodies about 2 ms per busy step, pool break about 105 us over the first 250 steps. `spikes/alloc-bench/tests/physics_allocations.rs` counts allocations: after warm-up the live bytes do not grow and the allocations per step stay flat (about 70; the step still allocates temporaries).
