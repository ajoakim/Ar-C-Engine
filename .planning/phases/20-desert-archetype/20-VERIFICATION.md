---
phase: 20-desert-archetype
status: passed
verified: 2026-12-05
---
# Phase 20 verification

| Criterion | Evidence | Result |
|-----------|----------|--------|
| 1. Iron-oxide palette, dry basins, craters, not Earth colours | `desert_terrain.rs`, `desert_palette_is_iron_oxide_and_seeded` (red > green > blue everywhere); 12 PNGs in `C:/development/gate-target/review20/` viewed after the last code change (seeds 1-3, four poses) | pass |
| 2. Thin butterscotch atmosphere at the limb, pale sky near the surface, clouds and water off | near-surface renders show a pale butterscotch horizon sky; limb glow visible (faint at the 1.5-radius orbit pose, clear at the terminator pose); `desert_world_forces_clouds_off_but_keeps_atmosphere_and_haze`; no water arm | pass (see limitations) |
| 3. Images viewed and corrected; rocky airless unchanged | 20-04 table of what was seen and fixed; `rocky_golden` (CPU hash + 3 image goldens) captured in 20-01 before any change and green after every plan | pass |

Gate: see 20-05-SUMMARY.md (tests, clippy, fmt, check-deps, CLI runs all green).

## Limitations
- Image goldens are per-machine hardware-adapter output (WARP crashes with STATUS_ILLEGAL_INSTRUCTION on the planetary pipeline here); the CPU hash golden is the strict portable guard.
- Basin and crater floors look grey-beige under the haze; orbit-pose limb glow is faint.
- Phase 19's seed 2 steep-wall tone step does not reproduce on the desert and was not touched on airless.
