# Phase 19: Generated Planet Selection and Rocky Airless - Context

**Gathered:** 2026-12-05
**Status:** Ready for planning
**Mode:** Autonomous run; decisions come from the locked Phase 18 decisions, the todo `2026-11-27-planet-generator-from-seed.md` and `docs/planetary-catalog.md`. No new user prompts.

<domain>
## Phase Boundary

`planetary_flight` starts a generated planet from `--planet-seed <n>` / `--archetype <name>`, and the rocky airless archetype renders as a Moon/Mercury-like world. Establishes the offscreen render-and-view review routine that also gates Phase 20. Requirements: CLI-01, CLI-02, ARCH-01, ARCH-04. Planetary extension and example app only; engine core untouched.
</domain>

<decisions>
## Implementation Decisions

### CLI
- `--planet-seed <n>` alone picks a weighted archetype via `PlanetProfile::from_seed(seed, None)`; `--archetype <name>` alone uses a default seed; both together use both.
- Unknown archetype name, or combining with `--dataset` or `--generator`, exits with a clear error naming the valid archetypes / the conflicting flag.
- A generated planet takes its radius, terrain seed and per-layer parameters from the profile; no RON file, no menu picker (Phase 18 D-02).
- Interaction with `user_settings.rs` file settings follows the existing rule: CLI wins, dropped file keys log a warning.

### Rocky airless rendering
- Atmosphere and clouds forced off from the profile's airless flags; sky is black with stars; terminator is sharp (no atmospheric scattering).
- Grey palette with albedo variation driven by seeded noise; a crater layer (seeded, deterministic, in the terrain generator, bowl plus rim, size-frequency spread) shaping height and normals.
- Real-time sun, F1 menu and RT options keep working; menu rows that no longer apply on an airless world show as disabled with a reason, as `needs --dataset` does today.

### Review routine (ARCH-04)
- Offscreen render of orbit, limb, near surface and terminator to PNG; the executor opens and views the images itself and fixes mismatches before the phase closes (see memory: render and look before asking the user to fly).
- The routine is a reusable script/command taking seed + archetype, so Phase 20 reuses it.

### Claude's Discretion
Module layout, flag parsing helper, crater parameters, palette values, star field implementation (reuse existing sky/star code if present), and test layout.
</decisions>

<code_context>
## Existing Code Insights

- `PlanetProfile`, `Archetype`, `spec_for`, `pick_archetype` in `extensions/planetary/planetary-core/src/profile/` (Phase 18).
- `planetary-app/src/lib.rs` (dataset and generator config), `user_settings.rs` (CLI vs file precedence), `settings_menu.rs` (disabled-row pattern).
- Cargo target dir C:/development/gate-target; never `cargo bench --benches`; no push; never name the reference game of local-research/ in code, commits, docs or planning files.
</code_context>

<specifics>
## Specific Ideas

Design source: `docs/planetary-catalog.md` (Archetypes, Seed behaviour). Existing offscreen render tooling in the repo should be reused for the review images.
</specifics>

<deferred>
## Deferred Ideas

Desert (Phase 20), ice (Phase 21), gas giants, rings, lava, ocean worlds, RON profile file, menu picker, star systems.
</deferred>
