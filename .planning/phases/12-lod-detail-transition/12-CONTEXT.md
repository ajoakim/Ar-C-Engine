# Phase 12: LOD Detail Transition - Context

**Gathered:** 2026-12-03
**Status:** Ready for planning
**Mode:** Auto-generated (user asked the autonomous run not to stop for discussion; ROADMAP goal is the spec)

<domain>
## Phase Boundary

Level changes during flight no longer show a blur-then-sharpen pop in surface colour and detail.
Requirements VIS-01..VIS-06. Success criteria: see ROADMAP.md Phase 12 (blend across level changes, a
scripted descent test with the v1.0 behaviour as the failing baseline, blend follows the geomorph
factor with no sync waits/cracks and also in the coarse-fallback path, no planetary types in the
generic render API, ADR extending or superseding ADR-0014).

</domain>

<decisions>
## Implementation Decisions

### Claude's Discretion
All implementation choices are at Claude's discretion. Use the ROADMAP goal and success criteria,
ADR-0014, the existing vertex colour geomorph (colour A/B with morph targets, plan 14-03/14-05 in
`lit_textured.wgsl`) and the Phase 11 v3 generator as the starting point. Human-flight confirmation
(criterion 1) is a checkpoint the user performs; do not claim it without their verdict. Render and
inspect frames offscreen first (`planetary-app/tests/orbit_review.rs` pose renderer).

### Known inputs from Phase 11
- v3 default; v3 streaming converges in 25 frames vs the v2-tuned bound 20 (tests pinned to v2).
- Terrain mesh reach (~18 km at 216 m altitude vs ~52 km horizon) is a separate follow-up.

</decisions>

<code_context>
## Existing Code Insights

Codebase context will be gathered during plan-phase research.

</code_context>

<specifics>
## Specific Ideas

Fragment detail already fades with pixel footprint (plan 14-05b); check whether remaining pops come
from colour A/B at level swaps, the coarse-fallback ancestor path, or detail fade thresholds.

</specifics>

<deferred>
## Deferred Ideas

Terrain reach vs horizon; orbit-scale range-aligned mountains; v3 streaming bound retune.

</deferred>
