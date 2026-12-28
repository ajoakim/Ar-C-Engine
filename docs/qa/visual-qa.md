# Visual and frame-time QA (ADR-0157)

A milestone that touches what the village looks like or how it runs is not done until the
close-up set and the walk have been generated, looked at and have passed. Wide shots from a still
camera and averages hid what a player sees standing 1 m from a wall or walking down a street;
v1.43 shipped with plaster patches, box plants and a flat base course that no wide shot shows.

## The close-up set

```
cargo run --release -p village-demo --bin village -- --closeups default --out target/qa/closeups --size 1920x1080
```

`apps/village-demo/assets/closeups.ron` lists subjects (each shot at 0.5 m, 2 m and 10 m, named
`<subject>_0.5m.png`, `_2m.png`, `_10m.png`) and free views (for example `view-windowbox-1m`,
the user's view of a plaster wall with a window box, a stone course, cobbles, a crate, a chair and
a table). It renders every picture in one session, depth of field off, as a flown window looks.
Subjects: plaster walls (ochre, green), a stone wall, window boxes, roof tiles, a table with
chairs, crates and barrels, an ivy cottage with potted bushes, meadow grass, the water edge and
cobbles for reference. Add a subject when a new material or prop type appears.

**Look at the pictures yourself** (open them, do not only count pixels) before and after each
fix, and record what you saw in the phase SUMMARY. Review questions, asked of every picture:

- Would a player 1 m away say this is a box, a flat card or a block?
- Is it flat colour, banded or posterised, or does it have patches with straight edges (a seam)?
- Does it repeat (the same stain, stone or leaf every few metres)?
- Is the texture sharp at 0.5 m (a texel bigger than a few pixels reads as blur)?
- Does the relief read (bricks, stones, plaster edges) next to the cobbles, which are the bar?
- Does it pop, shimmer or change a lot between 2 m and 10 m (level-of-detail steps)?

## Automatic checks

- `qa::banding` finds contour steps (plateaus of at least 10 identical pixels differing by one to
  three levels) in a smooth area; `the_closeup_set_draws_and_the_plaster_is_not_banded` fails
  above 2 percent. Tested on a quantised ramp (fails), the same ramp dithered, flat and noisy (pass).
- Seams: `build::tests::wall_uvs_run_on_across_facets_with_different_normals` pins the cause of
  the plaster patches (a texture phase per triangle).
- The walk: `village --walk default [--bench-frames n] [--walk-max <ms>]` flies
  `assets/walk.ron` (street level, 3.5 m/s, through the square and the three streets, turning round
  at their ends) offscreen on a hardware adapter and reports avg, p95, p99, max and the number of
  frames over 1.5 times the budget, for the CPU recording, the GPU time and the larger of the two.
  `the_walk_stays_inside_its_frame_budget` fails when the p99 is over 1.5 budgets or the worst frame
  over 3. `ARC_WALK_CSV=<file>` writes one line per frame with the position, to find a hitch.
  Pair it with `village --live --profile --tour apps/village-demo/assets/walk.ron` in a window.

A passing check is not a review: the numbers say nothing about a plant that is a box.
