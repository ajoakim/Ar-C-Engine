---
phase: 21-ice-archetype
plan: 01
status: complete
requirements: [ARCH-03]
---
# 21-01 Summary: desert golden

Phase 20 only captured a rocky golden. `tests/desert_golden.rs` (derived from `rocky_golden.rs`) adds a desert CPU hash golden (`tests/golden/desert_cpu.txt`) and orbit/limb/near-surface image goldens (`tests/golden/windows/desert_*.png`), captured on the tree with no ice change. Hardware adapter, same per-machine caveat as the rocky image goldens. Passed twice, near-surface PNG viewed (butterscotch horizon, red ground).
