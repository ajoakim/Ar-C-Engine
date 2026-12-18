# ADR-0133: Gothic arches, tracery, castle detail

Status: accepted (v1.23)

## Context

The abbey's arches were round and their faces showed concentric rings: `MeshBuilder::quad` takes its UVs from each quad's own corner and its own `a->d` axis, and the spandrel above an arch is sixteen thin slivers, so the stone texture restarted on every sliver and its courses ran along the slant of each one. The castle was a pink box with merlons.

## Decision

- `arched_wall` lays the faces above the opening out in wall-plane coordinates (`x/tile`, `-y/tile`, one texture across all the slivers: courses run straight through) and the soffit along the arch length (`arc/tile`, `z/tile`), via `quad_uv`. That is the root-cause fix; no texture or tile size was changed to hide the rings.
- `arch_points` gives a round arch or, with `pointed`, an equilateral Gothic arch (two arcs of radius 2r about the opposite springs, apex at `spring + r sqrt(3)`). The abbey bays and the castle gate are pointed; the clock gate, the bridges and doors stay round.
- `tracery` fills the head of a tall abbey opening with a sill, a transom, a mullion, two lancet heads and an eight-stone oculus ring, in beams.
- The castle: rough-stone walls and towers (stone, not the pink ashlar), ashlar dressings and quoins, machicolated parapets (a projecting band on stub corbels, merlons on the overhang), arrow slits on the curtain walls, string courses on the keep, and roofs that vary (slate on the north towers, tile on the south and on the turret).

## Consequences

- Wall-plane UVs of the left jamb and the spandrel agree; the right jamb box starts its courses at its own edge, so vertical joints can step by up to a tile at the arch.
- The tracery is not glazed and the slits are drawn as dark window leaves (they glow at dusk like the others).
