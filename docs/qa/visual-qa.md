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
cobbles for reference, the market fountain (round basin, ADR-0167) and chimney smoke at 5 m and 30 m. Add a subject when a new material or prop type appears.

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
  over 4 (ADR-0163 has the measured numbers behind both). `ARC_WALK_CSV=<file>` writes one line per frame with the position, to find a hitch.
  Pair it with `village --live --profile --tour apps/village-demo/assets/walk.ron` in a window.

- Flicker (ADR-0160): `village --flicker default --out target/qa/flicker --size 1280x720 --flicker-max 0.03`
  flies `assets/flicker.ron` (slow passes, well under a pixel of camera motion per frame: the stone
  town wall at 2.5 and 6 m, the church tower from the north street, a plaster wall, a timbered
  front, an oriel's timber side panel: ADR-0165, the fault shows only on an adapter whose depth tie-break moves, so run it on the AMD rig too) and measures the temporal second difference of the luminance, `|L(t-1) - 2 L(t) + L(t+1)|`,
  in the window (`roi` of the pass's first key) of each pass. A filtered picture moves smoothly
  under so small a step and its second difference is near zero; under-sampled detail, a crack
  between two meshes or two faces fighting for a pixel flip from frame to frame. The result is the
  share of window pixels over 6 levels, per pass; the check fails above 0.03 for any pass. Passes
  measured 0.001 to 0.011 on the shipped code and 0.161 on the tower before ADR-0160 (a 2 pixel
  seam between the wall pieces of the tower, and the corner faces that fought). **Look at
  `flicker_<n>_diff.png`** (the mean second difference of the pass, times 16): a vertical line, a
  patch of salt and pepper on a wall or a whole tower strip is the failure; grass in the wind,
  lamp flames and window light are meant to move, so a window keeps off them. Add a pass (eye,
  target, roi; a pair of keys 0.01 s apart is a jump the metric skips) for any new wall type.

- Walking-speed flutter (ADR-0161): `village --flicker apps/village-demo/assets/flicker_walk.ron --flicker-compare --out target/qa/flicker_walk --size 960x540 --flicker-max 0.002`
  flies the passes of the flicker path at 3.5 m/s twice, normal and with the shadow cache and the
  shadow level of detail off, and prints per pass the second-difference share of each and the share
  of window pixels where the two renderings differ by more than 6 levels (the error the far-cascade
  stagger, cache refit and shadow LOD introduce; camera motion makes the second difference itself
  large, 0.05 to 0.8, so that is not a limit). The check fails when the worst pass differs above
  0.002; measured 0.0000 on the shipped code (over the whole `walk.ron`: mean 0.000001, worst frame
  0.0005), so the cache and the LOD cost nothing visible. `--flicker-ss` compares with a 2x render
  box-filtered down instead (the aliasing of the textures; its mip choice differs by design, so it
  is a bisection aid with `--detail 0`, `--pom 0`, `--no-bump`, not a limit). **Look at
  `compare_<n>_diff.png`.**

A passing check is not a review: the numbers say nothing about a plant that is a box.

## Street acceptance walk (ADR-0172)

`village --street-audit` must print 0 findings. `village --tour-frames apps/village-demo/assets/tour_street.ron --out <dir> --size 1920x1080` renders the 142-key walk; log defects in `docs/qa/street_v2/defects.csv`. Live: `village --live --tour default`.
