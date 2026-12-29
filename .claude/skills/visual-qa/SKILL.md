---
name: visual-qa
description: Required before closing any milestone that changes the village's look or speed: generate, view and pass the close-up set and the walk test.
---
A milestone is not done until the close-up set and the walk have been generated, viewed and passed
(`docs/qa/visual-qa.md`, ADR-0157).

1. `village --closeups default --out target/qa/closeups --size 1920x1080` (every subject at 0.5, 2
   and 10 m plus the free views). Read the PNGs (a contact sheet is fine, but open the 0.5 m ones
   at full size) before and after each fix; write what you saw in the SUMMARY.
2. Ask of every picture: would a player standing 1 m from this say it is a box, flat, banded,
   repeating, blurry or patchy? Compare relief with the cobbles.
3. `village --walk default --size 1920x1080` and read cpu / gpu avg, p95, p99, max and the frames
   over 1.5 budgets; `cargo test -p village-demo --test gpu_village -- the_closeup the_walk`.
4. `village --flicker default --out target/qa/flicker --size 1280x720 --flicker-max 0.03` (ADR-0160):
   slow camera passes, temporal second difference of the luminance in each pass's window; read
   `flicker_<n>_diff.png` too (a line or a salt-and-pepper strip on a wall is a crack or a fight
   between faces).
5. `village --flicker apps/village-demo/assets/flicker_walk.ron --flicker-compare --out target/qa/flicker_walk --size 960x540 --flicker-max 0.002`
   (ADR-0161): walking-speed passes rendered normal and without the shadow cache/LOD; the share of
   wall pixels that differ must stay under 0.002. View `compare_<n>_diff.png`.
6. For a look-changing milestone, or when the user says it "feels off", run the `visual-review` skill
   (specialist `visual-reviewer` lenses, `visual-accuracy-researcher` for sourced values) and act on its
   ranked list; stills cannot judge motion, so keep steps 3-5.
7. Report honestly what is still weak. Never name or copy the reference photographs or games.
