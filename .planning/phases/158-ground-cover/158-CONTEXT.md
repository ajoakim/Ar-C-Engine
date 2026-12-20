# Phase 158: close-range ground cover

Goal: dense grass with wind, wildflower clumps, ivy and climbing roses on walls, cover that thins with distance (ADR-0144).

## Constraints

- The wind weight of v1.30 is `clamp(y * 0.08)^2`: full at 12.5 m, 0.0006 at the tip of a 0.3 m blade, so grass could not move.
- The material uniform has one free float, already carrying the amplitude.
- The placement mask `occupied` includes the whole town terrace, so no lawn inside the town had a blade.
- Grass is instanced geometry (no alpha cut in this milestone); the palette is a 4 texel texture, which the PBR path would blur to its mean in the mip chain.

## Decisions

A negative `PbrMaterialDesc::sway` is ground cover: amplitude is the magnitude, weight `clamp(y * 3)^2` (`wind_weight_low`, CPU twin and parity kernel, same file and parity row as v1.30). `world::built` is `occupied` without the terrace test. Meadow tufts are a three level `LodBatch` (64 thin blades, 14 wider, 3 wide) chosen by projected error, 0.65 m cells; flower clumps of 12 stems in red, violet and white; `foliage::climber` makes ivy (640 leaf cards) and roses (330 cards, a bloom per six) over four variants each; `world::climbers` finds the open faces of houses and walls from the footprints. The palette texture is 16 texels per colour.
