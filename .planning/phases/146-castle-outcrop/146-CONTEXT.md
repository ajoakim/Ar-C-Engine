# Phase 146: castle outcrop (context)

Goal (CST-03): the castle stood on a stone plinth like a pedestal. Cut and blend the terrain round the footing, vary the boulders.

Decision: `world::height` cuts a level floor and an 8 m rock face round the footprint; the triangles there are drawn as stone, mud and dry earth by `castle_rock`; `kit::boulder(seed, radius)` makes seeded boulders (sides, stretch, lean, height, lumpiness) scattered by `castle_rocks` and sunk 15 per cent into the ground; trees keep 16 m away. ADR-0141.
