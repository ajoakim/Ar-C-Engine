# Phase 47: GPU PBR pass, goldens and live viewer - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; decisions from ROADMAP Phase 47, REQUIREMENTS GPB-01..07 and the user's additions (no workarounds; bump, normal and parallax mapping; better lab look).

<domain>
## Phase Boundary
`extensions/conventional-3d` (module `lab_gpu`, `lab_live`, WGSL `lab_pbr.wgsl`, material and sheet fields, starter maps, sheets, tests, goldens), `engine-sdk::ComputeRunner`, the DX12 compiler default in `engine-render-wgpu`, and two repairs outside the lab: the planetary detail kernel carry (GPB-05) and the free-flight golden (GPB-06).
</domain>

<decisions>
## Implementation Decisions
- The pass is a compute program over storage buffers, not a raster pipeline: parity by construction with the analytic CPU sphere, and no texture binding, sampler or texture compare (GPB-01).
- Tolerance is measured, not chosen: bit-identical on WARP, one level on Intel Arc; bound is 2 levels, 0.02 percent of pixels above 1, mean 0.01; a negative control must fail it (GPB-02).
- One shared CPU golden (platform independent renderer) plus per-OS software-adapter GPU goldens; no hardware goldens; macOS has no GPU golden (ADR-0032) (GPB-02).
- `relief` enum plus `parallax_scale` in the material file; `Auto` keeps old files unchanged; bump slope per unit of texture coordinate (GPB-07).
- The live viewer is an `App` showing the lab image on one quad through the lit pipeline at ambient 1; `Vars` pick sheet, material, renderer (GPB-03).
- GPB-05: root cause found with the compiler matrix (DXC passes, FXC fails; the dev machine used DXC by accident via an unrelated PATH entry). FXC folds an unsigned wrap test. Separately a DXC build on that PATH crashes on any loop in a render shader (six-line repro); the software constructor defaults to FXC, hardware and window keep wgpu's default.
- GPB-06: quantised hash with a measured drift bound.
</decisions>

<deferred>
Image-based ambient from an environment file; parallax silhouettes and self-shadowing; viewer texture freeing (needs a `Resources` API); llvmpipe and Apple measurements (no such machine here); reducing and reporting the DXC 1.8.2505 crash upstream.
</deferred>
