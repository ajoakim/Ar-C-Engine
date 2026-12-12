# Phase 46: Material sheet and CPU reference render - Context

**Gathered:** 2026-12-12
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 46 and REQUIREMENTS LAB-01..05.

<domain>
## Phase Boundary
`extensions/conventional-3d` only: `lab` module, `material_lab` example, sample sheet and PNG, ADR-0061, docs. No GPU, no new dependencies beyond Phase 45's `ron` and `serde`.
</domain>

<decisions>
## Implementation Decisions
- Analytic spheres, one pinhole camera per grid cell, GGX plus two-colour sky ambient (LAB-02).
- Portable arithmetic only (no libm calls), so output is identical across platforms (LAB-02).
- CLI as an example (examples may use only the SDK and the crate) with exit codes 0/1/2 (LAB-03, LAB-04).
- Sheet fields beyond the required five default sensibly (LAB-01).
</decisions>
