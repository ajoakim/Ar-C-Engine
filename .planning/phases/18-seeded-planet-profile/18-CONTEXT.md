# Phase 18: Seeded Planet Profile - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Built from the user's locked discuss decisions (2026-12-05) in `.planning/todos/pending/2026-11-27-planet-generator-from-seed.md`; no new discuss run.

<domain>
## Phase Boundary

A seed (and optionally an archetype) deterministically yields a complete planet profile, verifiable by tests alone with no rendering. Requirements: GEN-01..GEN-04, DOC-01. Planetary extension only; engine core untouched.
</domain>

<decisions>
## Implementation Decisions (locked by the user)

- D-01 First-phase archetypes: airless rocky (Moon/Mercury-like), desert (Mars-like), ice (Europa-like). No gas giants, rings, lava or ocean worlds yet (catalog archetypes 3, 4, 5 in `docs/planetary-catalog.md`).
- D-02 Selection: `PlanetProfile::from_seed(seed, Option<Archetype>)`; a seed alone picks a weighted random archetype; same seed gives the same planet on every platform and thread count. The CLI flags are Phase 19, not this phase. No RON profile file and no menu picker.
- D-03 Per-archetype settings for atmosphere thickness and colour, clouds on or off, water on or off live in the profile (airless worlds: atmosphere and clouds off). Applying them to rendering is later phases.
- D-04 Order: profile and numbers first (from_seed, archetype table, golden tests, no rendering).
- D-05 Parameters come from independent seeded streams (the terrain's layer-seed scheme), so changing one never reshuffles the others. Deterministic integer-hash approach per CLAUDE.md (no third-party RNG output in goldens).
- D-06 An ADR records the profile and seed scheme and lists limitations (no gas giants, rings, lava, ocean worlds, RON file, menu picker, star systems).

Claude's discretion: module layout inside `extensions/planetary`, struct field names, exact weights and parameter ranges (take ranges from the catalog's common-parameter table, narrowed to the three archetypes).
</decisions>

<code_context>
## Existing Code Insights

Existing seeded layer scheme in `extensions/planetary/planetary-core` (terrain generator, PatchId, TerrainParams). Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/ in code, commits, docs or planning files.
</code_context>

<specifics>
## Specific Ideas

Design source: `docs/planetary-catalog.md` (How a planet is chosen, Archetypes, Seed behaviour).
</specifics>

<deferred>
## Deferred Ideas

Flags and rendering (Phase 19+), gas giants, rings, lava, ocean worlds, RON file, menu picker, star systems.
</deferred>
