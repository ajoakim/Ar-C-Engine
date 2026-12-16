# ADR-0118: Real window openings, rafter tails, cables and old houses

Status: accepted (Phase 109)

## Context

The v1.19 houses were boxes: the wall was one solid cuboid with the window frame and a glass quad stuck to its face, so there was no reveal, no depth in the light, and every roof ridge was dead straight.

## Decision

- `wall_face` builds the wall from cuboids around the openings (a full-height strip between windows, a piece under and a piece over each), 0.3 m thick, so every window and the tavern's open doorway is a real opening; the glass and the glazing bars sit 0.2 m back, and the sides of the neighbouring pieces are the reveal and the sill. A dark window (not lit) with shutters has them closed; a lit one has them open.
- Rafter tails (a timber beam every 0.7 m under both eaves), wires across the streets with a small lantern in the middle (`world::cables`, drawn in `build.rs`), and a smaller barrel and crate.
- `town::warp` displaces every vertex of a finished house by a smooth, seeded field: a lean of up to 0.4 %, a bow of the walls of a few centimetres and a sag of the ridge between the gables of 4 to 14 cm (the eaves stay put, the ridge moves most). The windows, beams and tiles move with the wall they sit on, so nothing detaches. Normals are not recomputed; the displacements are far too small to show in the shading.
- Tests: the glass of a front wall is behind the wall plane for forty seeds, and ridges differ from house to house but stay within 10 cm below and 50 cm above the nominal one.

## Not done

Curved streets and staggered building lines (the rows keep their layout and setbacks), the ruined abbey, a proper castle, door recesses and steps, more signage. Doors are still flat leaves in arched surrounds.
