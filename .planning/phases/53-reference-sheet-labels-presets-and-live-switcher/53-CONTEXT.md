# Phase 53: Reference sheet, labels, presets and live switcher - Context

**Gathered:** 2026-12-12
**Status:** Planned
**Mode:** Autonomous run; ROADMAP Phase 53, REQUIREMENTS SHT-01..04, ADR-0061/0062/0066.

<domain>
## Phase Boundary
`conventional-3d` (`lab.rs` presets and `LabelMode`, `lab_label.rs`, `lab_gpu.rs`, `lab_live.rs`, example `material_lab`), `assets/sheets/reference.sheet.ron`, tests, ADR-0067, docs. `lab_pbr.wgsl` and the params buffer stay unchanged.
</domain>

<decisions>
- Presets resolve into the existing camera, lights, sky, ambient and exposure fields at parse time; flag over sheet field over explicit fields.
- Labels are a CPU composite on the finished `RenderedImage`, called by `render_sheet` and `GpuSheet::run_blocking`; built-in 5x7 font; off by default.
- Live: `lab.preset` and `lab.labels` Vars, keys P and Enter (no new platform key).
- The reference sheet has a CPU golden and a GPU parity test but no per-OS GPU golden.
</decisions>

<deferred>
Mip filtering, AO/IBL (Phase 55), self-shadowing parallax (Phase 56), GPU-side label rendering, smoother silhouettes.
</deferred>
