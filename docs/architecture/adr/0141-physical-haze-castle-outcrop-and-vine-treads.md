# ADR-0141: Physical haze over the land, the castle as an outcrop, vines on every tread

Status: accepted (v1.28)

## Context

v1.27 left the distant forest cooler and hazier than reference 8 (VEG-04 not met), the castle on a stone plinth that read as a pedestal, and the vineyard with few rows, opaque leaves and wires too thin to see.

## Decision

- Forest tone, root cause by measurement: the mean colour of far forest in aerial.png was hue 160 (reference 8: 114 to 149), and with the aerial perspective off it was hue 133. The village raises `sun_irradiance` by up to 2 in daylight so the camera's sky reads as pale photographic blue, and the same irradiance drove the in-scatter added over the land, doubling the blue haze in front of every hill. `AtmosphereSettings::aerial_inscatter_gain` (default 1, uniform `a_ozone2.z`, applied to `sc.l` of geometry pixels in `fs_sky`) lets the scene undo that: the village sets `sky::haze_gain` (the reciprocal of the daylight part of the boost, 1 at and below the blue hour). Far forest is now hue 147 with the same saturation and value as the reference; the sky and clouds keep the boost. Tree tints and `aerial_distance_scale` were not touched. Planet scenes leave the gain at 1: a replayed flight of 33 dumped frames is byte-identical before and after.
- Castle as an outcrop: `world::height` cuts a level floor under the castle's footprint (`CASTLE_HALF`, `CASTLE_YAW`) and an 8 m rock face round it (`castle_distance`), blending into the natural hill over 22 m with ledge noise. The terrain triangles under it are drawn with bare stone, mud and dry earth by `castle_rock` (noise-broken edge) instead of grass; trees stay 16 m from the footprint. `kit::boulder(seed, radius)` makes a faceted boulder whose sides, stretch, lean, height and lumpiness follow the seed; `castle_rocks` scatters about 100 of them (large and dense by the face, none before the gate), half buried in the terrain. The footing of v1.27 is kept (buried) and its boulder tiers are gone.
- Vineyard: `vine_rows` follows the contour (perpendicular to the gradient averaged over 3 m) and keeps a 5 m row only where its middle and both ends are level on one tread with no riser within 0.7 m; 240 rows reach every terrace. `Surface::VineLeaf` is a brighter, yellower leaf texture with the gaps between the leaves cut by alpha (`alpha_cutoff` 0.5, the glTF mask path with its shadow pass); cards are smaller (0.19 to 0.29 m) and denser (90 a metre); wires are 3.5 cm. A close-up shot `vineyard-close` joins the gallery.

## Consequences

- The hill under the castle is changed terrain, so tree placement, the shots and anything that samples `world::height` follow it; the castle shot moved (eye in the valley above the town) because the old camera was inside the new crag's view of the crest.
- The stone ground reuses the castle's stone material at the terrain's 2 m UV, so the rock face is smooth and grey at distance; the earth to grass bands are triangle-sized steps (1.5 m).
- Vine rows cost about 1800 triangles each (240 rows), merged into the static meshes; leaves are cut, not blended, so a card edge shimmers a little under motion without TAA.
- Cloud shadows on the ground were not built: the village's surfaces are lit by the forward lit shader, which has no cloud mask (`cloud_shadow` serves only the planetary surface path).
- The aerial scale (6) is still a stylisation; the remaining difference to reference 8 is the unhazed hue (133 against about 114 to 120): the conifer albedo is a little cooler than a sunlit photograph.
