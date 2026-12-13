# Phase 56: Deep relief: parallax self-shadow and true displacement - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; ROADMAP Phase 56, REQUIREMENTS DSP-01..03, ADR-0061/0062/0068/0070.

<domain>
## Phase Boundary
`conventional-3d` (`lab.rs`, `lab_gpu.rs`, `lab_pbr.wgsl`, `lab_live.rs`, `material_file.rs`, example `material_lab`), tests, ADR-0071, docs, the reference sheet and its images.
</domain>

<decisions>
- One selector, `Depth` (`Standard` default, `Deep`, `Displace`), plus `self_shadow`, on the sheet and per material (material wins). Defaults keep every older golden.
- Displacement pushes a sphere inward by `parallax_scale * (1 - height)`, so the unit sphere stays the bounding volume and the integer coverage test of ADR-0068 is unchanged; ray-marched in the shell (48 + 8 bisection steps). Meshes fall back to `Deep`.
- Self-shadow is the tangent-space height-field march towards each light (16 samples, soft edge), shared by all three depth modes.
- Pole fix: sinusoidal projection (u times cos latitude), one multiply, keeps one (u, v) so maps, tangent frame, mip footprint and parallax scale stay valid; triplanar rejected (needs three fetches per map and a normal-map reorientation, and breaks the twin's single footprint).
- Exposure: opt-in `auto_exposure`, metered from a small CPU render by 99th percentile; the GPU path takes the same number.
</decisions>

<deferred>
Real tessellation, shadowing of the environment, anisotropic filtering, per-material exposure, bloom.
</deferred>
