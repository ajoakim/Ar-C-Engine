# ADR-0167: Round props read round (segment budget and a test) and chimney smoke as camera-facing sprites

Status: accepted

## Context

User feedback: the market fountain looked like a hexagon and the chimney smoke looked like translucent balls. The fountain basin was revolved with 8 segments, the column 12 and the water disc 16. Smoke was eight alpha-levelled UV spheres per chimney.

## Decisions

1. **Segment budget.** Rule: edge deviation r(1 - cos(pi/n)) under about 1 cm at 2 m for props seen close, fewer for small or far ones. Chosen: fountain basin 48, column 32, water disc 48 (basin r 2.2 m: sagitta 4.7 mm at n = 48); well 32; round towers and their roofs 32; turrets 24; cafe tables 24; hay bales 24; wheels 24; face discs 32; waterwheel hub 20; street lamps and flower pots 16; well bucket and cup 16. Octagonal church and clock-gate spires stay at 8 (they are octagonal by design). Barrels stay at 16 (r 0.4 m: 7.7 mm).
2. **Test.** `kit::town::tests::round_props_keep_their_minimum_segment_counts` counts the distinct azimuths of the outermost vertex ring of a prop (fountain at least 48, barrel at least 16), so a lowered segment count fails. Props whose outer ring is not a revolve (the well's square curb) are not in the table.
3. **Smoke.** One unit quad per puff, turned to the camera (`item.rotation = camera.orientation * roll`), with a 128x128 procedural RGBA texture (`anim::smoke_texture`: domain-warped lobes, three octaves of value noise, edge fade, warm grey darker at the bottom), an `alpha_blend` double-sided material per age level through the existing weighted OIT pass. 10 puffs per chimney, radius 0.3 to 1.8 m, slow roll, wind drift as before, alpha fades with age. No engine feature was added: engine-render, engine-render-wgpu and engine-sdk are unchanged, so planets are unaffected.

## Limits

- No soft depth fade against geometry (the engine has no depth-sampling transparent material); a puff inside a roof shows a hard edge. Upgrade when a soft-particle material exists.
- No warm underlight (not cheap without a new shader).
- One texture for all puffs (variety from roll and size).
- Measured on the local Intel Arc B580, `--bench --bench-frames 1500 --size 1920x1080`, 7f8f314 against this change (same machine, same tour): submitted triangles per frame average 29,595,375 against 29,636,314 (+0.14 per cent); mesh item triangles 3,687,332 against 3,671,328; frame wall time average 10.01 ms against 10.05 ms (p95 15.5 against 15.6 ms), so the 55 fps floor holds with large margin by wall time. Not run on the AMD rig.
- Close-ups viewed (dusk only; noon not rendered, Intel only): `docs/images/adr0167/fountain_2m_before.png` (octagonal basin) and `fountain_2m_after.png` (round), `chimney_smoke_30m_after.png`.
- The guard test `raised_revolve_segment_counts_do_not_creep_back` reads the kit sources and checks the widest revolve of each raised prop (turret, street lamp, flower pot, cafe set, round tower, face disc, well, hay bale, wheel, waterwheel hub); it parses source text, so a renamed function drops out of the table and the test then fails on the missing name.
