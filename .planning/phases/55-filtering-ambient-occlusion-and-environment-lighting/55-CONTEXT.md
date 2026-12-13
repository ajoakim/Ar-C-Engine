# Phase 55: Filtering, ambient occlusion and environment lighting - Context

**Gathered:** 2026-12-12
**Status:** Planned
**Mode:** Autonomous run; ROADMAP Phase 55, REQUIREMENTS FID-01..04, ADR-0061/0062/0068/0069.

<domain>
## Phase Boundary
`conventional-3d` (`lab.rs`, new `lab_mips.rs` and `lab_env.rs`, `lab_gpu.rs`, `lab_pbr.wgsl`, `lab_live.rs`, example `material_lab`, `material_file.rs`), tests, ADR-0070, docs, the reference sheet and its images.
</domain>

<decisions>
- Mips and environment are sheet fields with the old behaviour as default (`Bilinear`, `Off`), so the starter, relief and model goldens do not move; the shipped reference sheet turns both on.
- LOD from ray differentials against the tangent plane (sphere) or triangle plane (mesh); `log2` from float bits and a minimax polynomial (no libm); mip bytes are built on the CPU and handed to the GPU.
- Procedural environment (gradient plus lobes): SH9 irradiance, analytic roughness 0, four GGX-prefiltered cubes, all built in f64 with `+ - * /` and `sqrt`, passed to the GPU as numbers.
- AO: per-material `use_ao`; specular occlusion with an environment from a pow-free approximation of Lagarde's formula.
</decisions>

<deferred>
Anisotropic filtering, HDR image loading, horizon occlusion and environment shadowing, relief self-shadow (Phase 56), a GPU BVH.
</deferred>
