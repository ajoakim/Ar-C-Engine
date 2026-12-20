# ADR-0144: Ground cover with wind, per-stone cobbles, saturated chipped plaster, a cyan day and the far country

Status: accepted (v1.31)

## Context

Five private photographs of a commercial game and the references 3 to 8 were compared with the village at matching framings (phase 157). The biggest gaps that were engine or renderer capability, not asset count, were: lawns without grass inside the town, no wind on anything near the ground, cobbles of one colour, pale plaster that never chipped, a hazy pale daylight sky and a flat grey sea beyond the terrain.

## Decision

- Wind on ground cover: a negative `PbrMaterialDesc::sway` is ground cover. The vertex stages take `abs(sway)` as the amplitude and, for an instanced mesh, `wind_weight_low(y) = clamp(3 y, 0, 1)^2` instead of the tree weight (full at a third of a metre instead of 12.5 m). `wind_weight_low` is in `wind.wgsl` (embedded verbatim in the lit shader), with the CPU twin `engine_render::wind_weight_low`; the parity kernel now runs both weights over trees of 0 to 20 m and tufts of 0 to 0.6 m (tolerance unchanged, 2e-4 m). `validate` refuses a non-finite sway and no longer a negative one. A material with sway 0 still takes no branch, so planet and every other scene are bit-identical.
- Grass and flowers: `world::built` is the old `occupied` without the town-terrace test; the lawns inside the terrace now grow. Tall meadow grass is a three-level `LodBatch` of tufts of radius 0.45 m and height 0.8 m: 64 blades, 14 blades 2.1 times as wide, 3 blades 4 times as wide, the level chosen by the projected error of 0, 0.12 and 0.5 m (the existing LOD selection, 6 px), on a 0.65 m scatter grid. Flower clumps are 12 stems with their own leaves in red, violet and white. Their materials come from `cover_material`: the 4 colour palette as a 16 texel per colour PBR base map (a 4 texel map would blur to its mean in the mips), sway 0.07 to 0.14 m.
- Climbers: `foliage::climber` is a patch of leaf diamonds on a few wandering stems, dense at the foot, with a bloom per six leaves for roses. `world::climbers` places patches on the open faces of houses (ground storey, never in front of the door) and walls, where a point 1.2 m out is free; kinds are ivy 45 percent and roses in red, pink and cream. Four variant meshes per kind, instanced, turned to the face.
- Cobbles: `photo_pack::tint_stones` colours each stone of the paving height map (connected components of the height above four fifths of its mean, periodic) from ten factors (about two in five orange or rust) and lightens the rim; the joints keep their albedo and take the dirt afterwards. Snow weather skips it.
- Plaster: the wall bake never ran with photographic sets because the maps of a set differ in size (`shrink` to 384 px leaves 341, 256 and 341) and `wall_bake` returned `None` on a mismatch; `resize_square` brings them to the smallest side. Bake saturation 1.15 (was 0.85 x 0.95), stronger tints for blue, ochre, peach, green and rose plaster, building hue drift 14 percent (was 9), fallen plaster from a field value of 0.625 (was 0.745) showing brick or pale limestone courses.
- Daylight: `sky_style` multiplies the Rayleigh coefficients by (0.5, 1.15, 1.3) at full day (a cyan sky), `day_grade` gives saturation 1.25 and contrast 1.12 at full day (1.05 and 1.0 at and below 6 degrees, so dusk and blue hour are unchanged). Both live in the village app; `PostSettings` defaults are unchanged.
- Far country: `world::horizon_height` / `horizon_tone` and `build::horizon_ring`, a square-ray mesh from the terrain's edge to 10.4 km with ridges and a 2300 m snow massif at (7000, 6000), palette forest / rock / snow, one instance.

## Consequences

- The grass bank near the camera is several thousand tufts of 64 blades; on a software adapter the village renders slower. The LOD selection runs over all tuft instances every frame on the CPU (about 25 000 items).
- Ivy and roses are opaque diamonds (no alpha cut), flat patches that do not follow a wall's relief, and a patch on a wall that turns a corner stops at the corner. Roses on trellis arches, rose bushes on the ground and moss as geometry are not made.
- Fallen plaster shows brick under the building's tint, so under red paint the brick is red, and under blue paint it is dark; the stone does not read grey there. The tints of the walls were chosen by eye against the baseline pictures, not measured.
- Cobble stones are cut from a height map; a stone that the threshold merges with its neighbour takes one colour for both.
- The far country has no trees, no clouds' shadows and no relation to the hills inside the square beyond the edge; the snow line and rock band are noise-moved, the massif is one cone with noisy flanks. It is lit by the sun with the physical haze only (aerial perspective), no valley fog.
- A replayed planetary flight is byte-identical before and after (see the phase 161 verification).
