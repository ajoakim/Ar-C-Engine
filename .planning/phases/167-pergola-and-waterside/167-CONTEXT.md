# Phase 167: roses on a pergola, the jetty with a moored boat, reeds

Goal: a trellis pergola covered in climbing roses over the lane, and the waterside of the baseline courtyard picture: a timber jetty with steps and a moored rowing boat by the mill, reeds at the bank (ADR-0146).

## Decisions

- `pergola(len, seed)`: timber posts every 1.75 m, cross beams, side rails and rafters; roses are smooth leaf blobs (a revolved profile, 7 sides) up every post and along the top with pink bloom cubes (0.11 m). Solid cuboid clumps were tried first and read as black boxes.
- `rowboat()`: an open lofted clinker-style hull (9 stations, 5 points each, drawn from both sides), gunwales, three thwarts, two oars. `jetty(len)`: planks at 0.6 m above the water, pile pairs 1.6 m under it, bearers, steps down one side, the boat moored beside it. `reeds(seed)`: 11 to 16 leaning blades 1.4 to 2.3 m, some with a cattail head.
- Placement: the jetty on the water line (`WATER_LEVEL`), not on the bank's ground, its bank end where the ground is 0.4 m above the water (`JETTY_AT`; the bank at x = -22 is found from the height field and pinned by a test); seven reed clumps along the bank east of the mill (`REEDS`, each pinned to wet or just dry ground by the same test). The pergola crosses the first lane segment so the `lane` shot looks through it and the arch.
- New gallery shot `waterside`.
