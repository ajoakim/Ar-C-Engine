# ADR-0134: Street bends and facade detail

Status: accepted (v1.23)

## Context

Only the west street bent (v1.21); the north street and the south road were straight rows of boxes with flat doors, one shutter colour and no weathering at the foot of a wall.

## Decision

- `world::bend_x` bends the north street (2 m, between the square's mouth and the church front) and the south road (2.2 m the other way, to the bridge gate), zero at both ends so the church and the gate keep their place. Rows follow it, turned by half its angle (as the west rows do); `street_point` applies both bends to lamps, barrels, crates and props, and the cables and the street polylines follow. Two new shots, `north` and `south`, show them.
- Doors have three styles chosen by hash: arched stone, timber-framed with a transom board, and a plank door under a pent tile canopy; all have battens, a centre joint, strap hinges, a ring handle and a stone step. Shutters are slatted louvres in one of three paints per house (green, new `ShutterBlue`, red-brown).
- Plaster ageing: a new `PlasterDamp` surface (the grey plaster photograph, darkened) draws a ragged damp band on the foot of every plastered ground floor and rain streaks under some sills of plain walls.

## Consequences

- Plaster ageing is geometry on top of the wall (a 1.2 cm skin), not a map: it does not follow the texture and the band is a hard-edged strip.
- Two more surfaces (30 in all) and their GPU copies of the plaster and plank sets.
