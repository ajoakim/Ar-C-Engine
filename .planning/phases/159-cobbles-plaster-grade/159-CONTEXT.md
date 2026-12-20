# Phase 159: cobbles, plaster and the daylight grade

Goal: cobbles stone by stone in orange and grey, painted plaster that is saturated with large chipped patches, a cyan sky and a vivid daylight grade (ADR-0144).

## Decisions

- `photo_pack::tint_stones` cuts the height map of the cobble set into stones (texels above four fifths of the mean, joined across the tile's edge, raised until no stone is a third of the tile), gives each stone one of ten factors (orange, rust, sand, greys) and lightens its rim; the village applies it once to the albedo before the dirt in the joints.
- `look::wall_bake` brings the three maps of a set to one square size (`resize_square`) instead of refusing: this is the root cause of the unweathered walls. Saturation 1.15 (was 0.85 times 0.95), plaster tints stronger (blue 0.5/0.95/1.6, orange 1.85/1.1/0.55, red 1.6/0.66/0.58), hue drift of the building tone 14 percent. The bake's fall of plaster begins at a field value of 0.625 (was 0.745) and shows brick or pale limestone.
- `sky::sky_style` cuts the red Rayleigh by day (x0.5) and raises green and blue (x1.15, x1.3); `sky::day_grade` is saturation 1.25 and contrast 1.12 at full day, 1.05 and 1 below 6 degrees. All village only: `PostSettings` defaults are unchanged.
