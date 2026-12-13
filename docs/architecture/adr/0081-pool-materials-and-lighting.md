# ADR-0081: Pool scene materials, lamps and the look of the window

- Status: accepted
- Date: 2026-12-13
- Requirement/Phase: LOOK-04..08 / v1.12 Phase 65
- Related: ADR-0078 (the window), ADR-0080 (PBR in the lit path)

## Context

ADR-0078's window used flat colours and one texture per ball. With ADR-0080 the window can shade PBR surfaces; this ADR is what the pool scene feeds it.

## Decision

- `physics-demo/src/looks.rs` makes the maps, all plain RGBA8 data from deterministic CPU code (an integer-hash value noise that wraps, so the felt tiles):
  - felt (cloth and the cushion rubber): 512 px tile of 0.2 m, three fibre octaves and per-texel grain as height, a normal map from the height field, roughness 0.96, reflectance 0.2;
  - rails: the CC0 walnut scan ambientCG Wood066 (512 px albedo, normal, roughness; copied to `assets/pool/wood066/` with its `source.ron`, `THIRD_PARTY_DATA.md` lists it), uv at 0.35 m per repeat with the grain along the longer side of every face, a clear coat of 0.7 (roughness 0.12) as varnish;
  - balls: 1024 x 512 colour map on the sphere mesh's layout (stripes with a soft band edge, number discs, the cue ball's dots) with numerals taken from the existing 3x5 glyphs, bilinearly smoothed and thresholded so the corners are round, plus a 256 x 128 ORM map (resin 0.2, printed spots 0.35) and a full clear coat (roughness 0.04): the phenolic look is a rough-ish base under a glossy layer;
  - pearl sights and slate: single colours with roughness, the sights coated.
- Table pieces are drawn from boxes made at their real size (`sized_box_mesh`) so the uv follow metres; one mesh per distinct size and surface.
- Lighting: three warm spot lights 1.55 m over the table (cones 0.40 to 0.85 rad), their shadows by the engine's local shadows, a dim sun with cascaded shadows as a window fill, contact shadows and screen-space AO, ACES tone mapping with a little bloom. The ambient (0.05) is also the environment the balls and the varnish reflect.
- The CPU ray tracer of ADR-0078 (`pool_render`) and the picture gate are unchanged: they remain the deterministic regression image of the scenes and are not claimed to look like the window.

## Alternatives Considered

1. Procedural wood: the scan is CC0, small (780 KB for three maps) and reads as real wood; a procedural grain would have cost more code for less.
2. One texture atlas for all balls: 16 separate 1024 x 512 maps (about 3 MB each with mips on the GPU) keep the code simple; atlasing waits for a reason.
3. Lamp shapes (area lights): not available in the engine; the highlights are points.

## Consequences

- The window shows felt weave, wood grain, readable numbers and one highlight per lamp on each ball, reviewed in `docs/images/physics/pool/live_*.png`.
- Memory: about 50 MB of GPU textures for the balls (16 separate maps).

## Limits

No TAA (rail edges alias), no pocket interior detail, cushion jaws are the physics boxes (flat lumps at the mouths), the room is black, the felt has no sheen or nap direction in the shading, balls do not reflect each other or the table (the environment is one ambient colour).

## Evidence

`looks.rs` tests (determinism, tiling, unit normals, scan decodes, printed numbers and roughness, glyph coverage), `tests/live.rs` pictures (`a_close_view_shows_glossy_balls_felt_and_wood` and the wide scenes), inspected for this phase.
