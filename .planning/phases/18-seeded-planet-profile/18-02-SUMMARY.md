---
phase: 18-seeded-planet-profile
plan: "02"
subsystem: planetary-core
tags: [profile, archetype-table, from-seed]
requires: [18-01]
provides: [ArchetypeSpec TABLE, pick_archetype, PlanetProfile::from_seed, from_seed_with_stream, to_bytes]
key-files:
  created:
    - extensions/planetary/planetary-core/src/profile/table.rs
  modified:
    - extensions/planetary/planetary-core/src/profile/mod.rs
metrics:
  completed: 2026-12-05
---

# Phase 18 Plan 02: Archetype table and from_seed Summary

Weighted archetype table (rocky airless 14, desert 14, ice 8; total 36) and `PlanetProfile::from_seed(seed, Option<Archetype>)` built from per-parameter streams, using only `+ - * /`.

- Task 1 `88a1b35`: `table.rs` (`ArchetypeSpec`, `TABLE`, `spec_for`, `pick_archetype` with integer cumulative weights clamped to total-1). 3 tests: weights/boundaries, range sanity, 20000-seed distribution within 3 points.
- Task 2 `83ae8eb`: `from_seed`, `from_seed_with_stream` (hidden test hook), `to_bytes` (124 bytes: seed LE, archetype index, 14 f64 `to_bits` LE in documented order, atmosphere/clouds/water bytes), star colour lookup over knots 3000/4000/5000/6000/7500/9000 K. The archetype stream is read only when no archetype is forced, so a forced pick equals the free pick. 4 tests added (forced == free, 20000 seeds plus u64::MAX finite and in range, formulas, override independence).
- Verify: `CARGO_TARGET_DIR=C:/development/gate-target cargo test --release -p planetary-core --lib profile` -> 12 passed, 0 failed.

## Final ranges (Earth = 1 for radius, density, thickness)
| Archetype | weight | radius | density | rotation h | tilt deg | star K | AU | atmosphere | clouds | water |
|---|---|---|---|---|---|---|---|---|---|---|
| rocky airless | 14 | 0.3-0.9 | 0.6-1.0 | 20-700 | 0-10 | 4500-7500 | 0.4-1.2 | none | off | off |
| desert | 14 | 0.4-1.3 | 0.6-1.0 | 10-40 | 0-40 | 4500-7000 | 1.2-2.0 | thin, 0.02-0.3, base rgb (0.85, 0.6, 0.35), shifts toward grey 0.6 by up to 0.5 | off | off |
| ice | 8 | 0.3-0.9 | 0.4-0.8 | 40-200 | 0-15 | 4500-7000 | 3.0-10.0 | none | off | on (frozen ocean) |

All starting values from the plan were kept unchanged.

## Deviations
None. Note for the ADR: ice uses `water = true` to mean frozen ocean; airless and ice carry thickness 0 and colour [0,0,0] so their bytes do not depend on unused streams.
