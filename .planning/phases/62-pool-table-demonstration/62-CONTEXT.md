# Phase 62 context

Goal: the exit test of the milestone, a pool table with a rack, a cue strike, six pockets, materials, pictures and a live window (POL-01..04, and SOL-04's `--live` moved here from Phase 60). Decisions are in ADR-0078.

- Pool content lives in `physics-demo` (tier 7); `physics-core` only gains the general `World::apply_impulse`.
- Live window: the engine's wgpu path through `engine-sdk` (allowed for extensions; ADR-0074 foretold it). The SDK has no texture update or material removal, so a per-frame CPU image would leak; meshes plus generated ball textures do not.
- Phase 61 gaps that matter: the cushion nose is built as a 45 degree turned box (ADR-0077) at 36.3 mm; no squirt (recorded); creep of a ball on a tower is irrelevant here.
- Out of scope: pool rules (turns, fouls), an aiming UI, sound.
