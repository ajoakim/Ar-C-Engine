---
phase: 30
plan: 3
requirements-completed: [TER-03, TER-04]
commit: ab9d779
---

# 30-03 Summary

Parity tests, tolerance table and viewed renders.

**Built.** `planetary-core/tests/gpu_detail_parity.rs` (procedural: earthlike, rocky, desert, ice, levels 0 to 22, face edges) and `planetary-dataset/tests/gpu_detail_parity.rs` (fixture and real `gebco-l6s`); `GPU_DETAIL_PARITY` (height abs 0.005 m + rel 2e-6, position abs 0.01 m + rel 4e-7, normal abs 1e-3 plus `NORMAL_HEIGHT_ERR_M / spacing`).

**Numbers (ADR-0045).** WARP and Intel Arc B580 agree: procedural height at most about 0.002 m, normal at most 1.4e-3 (earthlike) and 2e-2 at level 22 (inside the scaled tolerance); dataset height at most 0.00024 m, normal at most 1e-6. Lit CPU against GPU renders (orbit, limb, near, four worlds, both adapters) differ by at most 1 channel level (4 on one WARP orbit frame); they were viewed.

**Partial / deviations.** TER-03 is partial: morph targets and uv are not produced by the GPU (closed in v1.6 Phase 34). Seam check: viewed multi-patch renders show no cracks; a dedicated shared-border unit test was not added. Later (78add70) detail parity skips on WARP because its shader compiler crashes on the kernel (`docs/limitations.md`).
