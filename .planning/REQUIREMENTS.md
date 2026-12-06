# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-05
**Milestone:** v1.2 Planet Generator
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: planet generation, archetypes, palettes and crater layers live only in the planetary extension; the engine core is unchanged. Design source: `docs/planetary-catalog.md`; locked decisions: `.planning/todos/pending/2026-11-27-planet-generator-from-seed.md`.

## v1.2 Requirements

### GEN: Seeded planet profile
- [x] **GEN-01**: `PlanetProfile::from_seed(seed, Option<Archetype>)` derives every parameter from independent seeded streams, so changing one parameter never reshuffles the others
- [x] **GEN-02**: Same seed and archetype give byte-identical profiles on every platform and thread count, enforced by golden tests (no rendering needed)
- [x] **GEN-03**: Archetype table with weights; a seed alone picks a weighted random archetype among rocky airless, desert and ice
- [x] **GEN-04**: Profile carries radius, mass and gravity, rotation and tilt, star colour and distance, and per-archetype atmosphere, cloud and water settings

### CLI: Selection
- [x] **CLI-01**: `--planet-seed <n>` and `--archetype <name>` flags on `planetary_flight`, with clear errors for unknown names and for combining with `--dataset` or `--generator`
- [x] **CLI-02**: Real-time sun, F1 menu and RT options keep working on generated planets; airless worlds switch atmosphere and clouds off

### ARCH: Archetypes (one at a time, each reviewed offscreen)
- [x] **ARCH-01**: Rocky airless (Moon/Mercury-like): palette, crater layer, black sky with stars, sharp terminator
- [x] **ARCH-02**: Desert (Mars-like): iron-oxide palette, thin butterscotch atmosphere, craters, dry basins
- [x] **ARCH-03**: Ice (Europa-like): ice palette and specular, ridges and few craters, no or thin atmosphere
- [x] **ARCH-04**: Each archetype is reviewed from offscreen images the executor views itself before the next one starts

### DOC: Decisions
- [x] **DOC-01**: ADR for the planet profile and seed scheme; limitations (no gas giants, rings, lava, ocean worlds, RON file, menu picker, star systems) recorded

## Future Requirements
- Gas giants with a virtual-surface pressure clamp; rings; lava and ocean worlds; RON profile file; menu picker; star systems (one to three stars)
- v1.3: backlog 999.2 (multi-scale, then strategy map)

## Out of Scope
- Engine-core changes, ECS, physics, scripting, weather (CLAUDE.md scope discipline)
- Dataset-backed planets other than Earth

## Traceability
| Requirement | Phase | Status |
|---|---|---|
| GEN-01 | Phase 18 | Complete |
| GEN-02 | Phase 18 | Complete (goldens: Windows only until hosted CI) |
| GEN-03 | Phase 18 | Complete |
| GEN-04 | Phase 18 | Complete |
| CLI-01 | Phase 19 | Complete |
| CLI-02 | Phase 19 | Complete |
| ARCH-01 | Phase 19 | Complete |
| ARCH-02 | Phase 20 | Complete |
| ARCH-03 | Phase 21 | Complete |
| ARCH-04 | Phase 19 | Complete |
| DOC-01 | Phase 18 | Complete |
