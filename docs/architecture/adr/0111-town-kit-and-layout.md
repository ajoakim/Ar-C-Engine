# ADR-0111: Town kit and layout (village overhaul)

Status: accepted (Phases 98 and 99)

## Context

The v1.17 village was rejected: identical boxy houses, flat thatch, an empty plaza, no enclosure, no tower. A recognisable old-town look needs varied buildings in continuous rows around narrow streets, with a few landmarks.

## Decision

- `conventional_3d::kit::town`: `TownSpec` (seeded: width, depth, floors, jetty, roof shape gable / hip / half-hip / pyramid, roofing tile / slate / thatch, plaster colour, timber pattern cross / diamond / K-brace / herringbone, dormers, chimney, oriel, corner turret, balcony, shutters, flower boxes, sign, door, drainpipe) and `townhouse(&TownSpec) -> (Parts, lamp points)`. Beams are real cuboids; windows are painted frames and glass quads proud of the wall (no cut openings). Also `clock_gate`, `round_tower`, `stone_bridge`, `town_wall`, `castle`, hanging signs and lanterns, street lamps, pots, cafe sets, a fountain, vine rows. A model is a set of meshes split by `Surface`; plaster colours are separate surfaces because a material has one tint.
- `apps/village-demo/world.rs` lays buildings in rows whose widths are scaled to fill a street edge exactly, so streets are enclosed by continuous frontage. Tests: no two footprints overlap, none stands in a street or the square, and the main streets have a house on both sides every few metres.
- A river terrace with a stone bridge and twin gate towers, a town wall, vineyard terraces on the hill and a hilltop castle silhouette.

## Not done

Streets are straight polylines (no winding), the half-hip is simplified, there is no ruined abbey, no cut-out window openings, no interiors but the tavern.

## Consequences

Buildings are data plus a seed; the same seed gives the same bits (tested).
