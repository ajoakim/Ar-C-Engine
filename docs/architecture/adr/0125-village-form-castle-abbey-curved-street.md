# ADR-0125: Castle, ruined abbey, curved west street and more varied houses

Status: accepted (Phase 117)

## Context

The aerial view showed a toy castle on a cone and boxy rows of similar houses along straight streets (v1.20 audit).

## Decision

- `kit::castle()` is a curtain wall with merlons round a courtyard, four round towers with conical roofs, a gatehouse with an arched passage, a keep with a hipped roof and a turret, and a tiled hall; the village scales it by 1.3. The castle hill is a bell with a level crown 72 m across (it was a Gaussian cone).
- `kit::abbey_ruin()`: a nave and choir 10 by 32 m whose arcades of arched bays are broken off at different heights, a west front with a doorway, a choir wall, a crossing tower stump, a flagged floor and fallen stones. It stands on a levelled terrace at (64, -40), west front to the town. `Parts::scaled` scales a kit part with its texture coordinates.
- The west street bends (`world::bend`, an S of 3.2 m between the square and the gate); its two rows of houses, the lamps, pots, cables, crates and the paved polyline follow it. Houses turn by half the street's turn: a whole turn made neighbouring corners collide, and the overlap test failed.
- `row()` steepens every roof (up to 1.45 times), gives upper storeys a jetty of 0.3 to 0.4 m on most houses, adds dormers to eave-front houses, oriels and chimneys, and varies the setback of each house.
- New shots `castle`, `abbey` and `sky`; `aerial` is re-aimed to show the castle on its hill and the abbey.

## Consequences

The arches of the abbey are round, not pointed, and the ashlar texture shows ring patterns on the arch faces (the spandrel texture coordinates are per tile, not per arc). Only the west street bends; the other streets, the square and the lanes are straight. The castle is still generated boxes and cylinders without a courtyard interior.
