# Phase 20: Desert Archetype - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from Phase 18/19 context, ROADMAP Phase 20 and `docs/planetary-catalog.md`. No user prompts.

<domain>
## Phase Boundary

Desert (Mars-like) archetype renders: iron-oxide palette, dry basins and craters, thin butterscotch atmosphere (visible at the limb, pale sky near surface), clouds and water off. Requirement ARCH-02. Rocky airless world must be unchanged (image-diff golden). Planetary extension and example app only.
</domain>

<decisions>
## Implementation Decisions

- Reuse the Phase 19 mechanics: `Surface` selector, crater layer, palette-by-archetype, `--archetype desert` CLI path, and the offscreen review routine (`docs/planet-review-routine.md`).
- Palette: iron-oxide reds/oranges with seeded albedo variation; darker basalt in basins.
- Dry basins: low-frequency seeded depressions in the height layer, flat floors, no water.
- Craters: same crater layer, fewer and more eroded than airless (lower rim height).
- Atmosphere: thin, butterscotch scattering colour from the profile's atmosphere settings; pale sky near the surface, visible limb glow from orbit; clouds and water off.
- Golden: capture an image-diff golden of the rocky airless world before changes and assert it is unchanged after.
- Review: executor renders orbit, limb and near-surface PNGs, views them itself, fixes mismatches before phase close.

### Claude's Discretion
Colour values, basin parameters, atmosphere coefficients, test layout.
</decisions>

<code_context>
## Existing Code Insights
Phase 19 outputs in `extensions/planetary/` (profile, terrain params, palette, CLI, review test). Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/ anywhere.
</code_context>

<specifics>
## Specific Ideas
Design source: `docs/planetary-catalog.md` Archetypes.
</specifics>

<deferred>
## Deferred Ideas
Ice (Phase 21), dust storms, polar caps, moons, RON profile file, menu picker.
</deferred>
