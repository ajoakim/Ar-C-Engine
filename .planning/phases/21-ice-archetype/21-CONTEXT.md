# Phase 21: Ice Archetype - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from Phase 18-20 context, ROADMAP Phase 21 and `docs/planetary-catalog.md`. No user prompts.

<domain>
## Phase Boundary

Ice (Europa-like) archetype renders convincingly: ice palette with specular, ridges, few craters, no or thin atmosphere; the generator then covers all three first-phase archetypes. Requirement ARCH-03. Rocky airless and desert worlds must be unchanged (goldens). Planetary extension and example app only.
</domain>

<decisions>
## Implementation Decisions

- Reuse Phase 19/20 mechanics: `Surface` selector (add `Ice`), crater layer (few, shallow), palette_for, `--archetype ice` CLI path, golden approach and review routine (`docs/planet-review-routine.md`).
- Palette: white-blue ice with brown-red lineae streaks (seeded), albedo high.
- Ridges: seeded ridge/fracture layer in the height field (long double ridges), low relief overall.
- Specular: ice surface gets a specular term; add via existing material/lighting path if one exists, otherwise a minimal per-archetype specular parameter. No new render passes.
- Atmosphere: none (or very thin, per profile); clouds and water off.
- Goldens: rocky airless and desert goldens from Phases 19/20 must remain unchanged.
- Review: executor renders orbit, limb, near-surface and terminator PNGs, views them itself, fixes mismatches before phase close. Also check the generator covers all three archetypes end to end (seed-only picks each across a range of seeds).

### Claude's Discretion
Colours, ridge parameters, specular model, test layout.
</decisions>

<code_context>
## Existing Code Insights
Phase 19 and 20 outputs in `extensions/planetary/`. Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/ anywhere.
</code_context>

<specifics>
## Specific Ideas
Design source: `docs/planetary-catalog.md` Archetypes.
</specifics>

<deferred>
## Deferred Ideas
Gas giants, rings, lava, ocean worlds, cryovolcanic plumes, RON profile file, menu picker.
</deferred>
