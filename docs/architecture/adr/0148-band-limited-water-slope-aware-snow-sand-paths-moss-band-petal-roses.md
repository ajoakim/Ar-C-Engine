# ADR-0148: Band-limited water, five-wave spectrum, snow by face, sand footpaths, a moss band, petal roses

Status: accepted (v1.35)

## Context

The waterside shot showed regular stripes across the water, the peak's snow followed height only, the footpaths were grey-brown, the rose beds had cube blooms, the wall-foot moss was dark leaf clumps hidden by the meadow, the courtyard plaster was still mottled and the reeds went black at a distance. ADR-0147 left them open.

## Decision

- Water (shader touched, CPU twin and parity row). Two causes. (1) The surface was three sinusoids of nearly equal steepness: at close range they read as parallel stripes. `WAVES` (twin) and `wave()` (shader) are now five waves from scattered directions with falling steepness for the short ones. (2) Nothing limited a wave to what a pixel can resolve. `WaterSettings::band_limit` (0 = off, the default; the village sets 1) fades each wave by the pixel footprint on the plane: weight 0 below two footprints per wavelength, 1 above eight, a smoothstep between (`band_weight`; footprint from the plane points of the neighbouring pixel rays, `water_footprint`). The twin is `water_normal_at` / `water_shade(.., footprint_m)`; the flag travels in `screen.z` of the water uniform and the off path multiplies by 1, so it changes no bits. `water_gpu` runs the twin comparison with the limit off and on (worst 1.0 and 0.85 of 255). The village's wave height is 0.014 m (was 0.03).
- Planets are unchanged: no planetary path uses the water plane (the sea has its own normal in `lit_textured.wgsl`), and `replay_dump` of `flight.path` (54 frames at 480x270) was byte-identical before and after.
- Snow by face. No shader: the horizon ring's colour is a vertex palette position. `horizon_tone(x, z, h, up)` takes the y of the surface normal over 150 m (`horizon_up`); the snow line drops by up to 900 m per unit of `up` below 0.9 (higher on steep ground, lower on flat) and a face below about 0.55 to 0.8 stays rock. Result: snow on the up-facing crests and flanks, bare rock on the steep faces. Resolution is the ring's cell (about 400 m).
- Sand footpaths: the dirt photograph keeps its grain and relief; `sandify` replaces its colour by a sand tone at the same relative brightness (the library has no sand photograph).
- Moss: `Surface::Moss` (the meadow photograph tinted green, flat green without photographs). `kit::wall_moss` is one continuous band of 0.3 m columns, 0.1 to 0.5 m up each face and 0.15 to 0.45 m wide on the ground, heights from smooth noise. The meadow leaves a bare strip along walls (`world::at_wall_foot`, 1.1 m) so the band is not under grass. The `wallfoot` camera moved into that strip.
- Roses: a bloom is five two-sided petal cards in a cup (`bloom`), twelve per bush, not a cube.
- Plaster wear: fewer and smaller chips, smaller tone spread (all painted walls). Reeds: more, wider blades on the moss surface.

## Consequences

- `band_limit` is a settings field, not a flag; the docs name no new flag.
- The sand tone and the band thresholds are tuned from pictures, not measured against a reference.
- Not done: tower scaffolding; the peak's snow cannot show features below the far ring's cell.
