# Phase 83 verification

- SCT-01: `scatter::tests` (same seed same bits, every pair at least the spacing apart, density, masks, scale, tilt, cap and invalid settings).
- SCT-02: `foliage::tests` (indices, unit normals, bounds, triangle budgets, outward winding, both faces for blades).
- SCT-03: `gpu_scatter` passes on the hardware adapter and on WARP (`ARC_SOFTWARE=1 ARC_REQUIRE_ADAPTER=1`); picture `docs/images/meadow-scatter.png` read.
- SCT-04: `docs/sdk-usage.md` section, ADR-0099.
