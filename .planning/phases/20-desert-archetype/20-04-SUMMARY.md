---
phase: 20-desert-archetype
plan: 04
status: complete
requirements: [ARCH-02, ARCH-04]
---
# 20-04 Summary: render-and-look pass

`generated_review` supports `ARC_GEN_ARCHETYPE=desert` (new limb sky assert, `ARC_GEN_NO_ATMOSPHERE` debug switch); `docs/planet-review-routine.md` has the desert checklist. Renders: `C:/development/gate-target/review20/desert_{1,2,3}_{orbit,limb,near_surface,terminator}.png` (12 files, all opened with Read after the final code change; the final set was 800x450 on the hardware adapter).

## What I saw and fixed
| Image | What I saw | What I fixed |
|-------|-----------|--------------|
| desert_1 orbit/limb (first render) | Craters and basin floors pale pink-white (haze lit them); surface saturated orange; basins invisible; no limb glow | Atmosphere planet radius now starts at the lowest possible terrain (`desert_atmosphere`), the composite assumes the ground is never below it |
| desert_1 orbit (palette on normalised height) | Plains at column 0.62 of a 66 km range, basins invisible | Desert column from height in metres around the plains (`desert_t`, `DESERT_H_SPAN_M`) plus a smooth basin-darkening field; exact inverse in `v1_uv` |
| desert_1 orbit (steep height gain) | Hexagon-shaped tone rings around small craters (coarse cells aliasing a steep colour gain) | Gentle height gain (22 km span), basin darkening via its own smooth field |
| desert_1 near_surface | Black sky with stars, no pale sky | Mie 14e-6, Rayleigh 16e-6 x (0.5 + thickness) from the profile colour, blue absorbed by a low dust layer: pale butterscotch sky at the horizon |
| desert_1 orbit (craters up to 38 km deep) | Huge bowls inflate the height range and the atmosphere floor | Crater floor cap (flat-floored craters, 3 km x radius/Earth), sea_level floor tightened |
| final seeds 1, 2, 3 | Iron-oxide orange palette, dark dusty basin patches and flat-floored craters, low-rim craters, no water or clouds, warm glow at the limb in orbit and terminator views, pale butterscotch near-surface sky, soft terminator; seeds clearly differ; no hexagon patches or terraces | none needed |

Phase 19 open issue (seed 2 near-surface straight tone step on a steep crater wall) does not reproduce on the desert (seed 2 near-surface shows a smooth shaded wall); the airless case was not touched to keep its golden bit-identical.

## Known limitations
- Basin and crater floors read grey-beige under the haze (dark basalt veiled by the atmosphere); the limb glow from the 1.5-radius orbit pose is faint, clearer at the terminator pose.
- Image goldens and review renders use the hardware adapter (WARP crashes on this pipeline here).
