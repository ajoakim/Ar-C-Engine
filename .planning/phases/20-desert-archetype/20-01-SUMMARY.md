---
phase: 20-desert-archetype
plan: 01
status: complete
requirements: [ARCH-02]
---
# 20-01 Summary: rocky-airless golden

Captured on the untouched tree (no `src/` change):
- `tests/rocky_golden.rs`: `rocky_airless_cpu_golden` (FNV hashes of palette, 256 samples, 3 patch_samples, level-4 mesh uv, max_relief/sea_level) and `rocky_airless_image_golden` (320x180 orbit, limb, near_surface).
- `tests/support/review_view.rs`: pose helpers copied from generated_review.rs (which is unchanged).
- Goldens: `tests/golden/rocky_airless_cpu.txt`, `tests/golden/windows/rocky_airless_{orbit,limb,near_surface}.png`. All three PNGs viewed: grey cratered world on stars (orbit disc, limb horizon, near-surface crater), not black or a hexagon.

## Deviation
WARP (software adapter) crashes with STATUS_ILLEGAL_INSTRUCTION on the planetary pipeline on this machine (the simple atmosphere_ring scene works). The image golden therefore renders on the hardware adapter by default (`ARC_GEN_SOFTWARE=1` selects software). The image goldens are per-machine GPU output; the CPU hash golden is the strict, portable guard.

Commit: 355d902.
