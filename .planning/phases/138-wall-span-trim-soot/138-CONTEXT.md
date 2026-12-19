# Phase 138: wall span, trim, soot, castle stone (context)

Goal: close the v1.25 weathering gaps (long-wall 9 m repeat, trim taking the wall bake, no chimney soot, no eave streaks) and make the castle read as stone.

The castle's rough stone was one tinted photograph with no variation at distance (a pale flat block). It becomes a wall surface baked by `texgen::weathered_stone`.

Decision: two-period-wide bake (`WALL_SPAN`), `Surface::Trim`, `Surface::Soot`, eave streaks in the kit, `Surface::CastleStone`. ADR-0138.
