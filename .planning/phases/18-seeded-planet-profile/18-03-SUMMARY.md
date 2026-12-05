---
phase: 18-seeded-planet-profile
plan: "03"
subsystem: planetary-core
tags: [profile, goldens, independence, determinism]
requires: [18-02]
provides: [profile independence, golden, thread-count and distribution tests]
key-files:
  created:
    - extensions/planetary/planetary-core/tests/profile.rs
metrics:
  completed: 2026-12-05
---

# Phase 18 Plan 03: Profile tests Summary

Tests only (`620d32a`), no library change. `tests/profile.rs` has 5 active tests plus one ignored `dump` helper used to print the golden literals.

- `independence`: seeds 3, 0x0007_5EED_2026_0001, 987654321 x 3 forced archetypes x 8 params; the stream replaced with `stream_seed ^ 0xDEAD_BEEF`. Fields outside the param's owned set are bit-identical (`to_bits`), flags unchanged, and an owned field changes (skipped for airless thickness and hue, constant by table).
- `distribution`: free pick over seeds 0..20000 gives rocky 7837, desert 7770, ice 4393 (39.2, 38.9, 22.0 percent against 38.9, 38.9, 22.2 expected); pinned and within 3 points.
- `golden_hashes`: FNV-1a 64 of `to_bytes()` for 36 profiles (9 seeds x free + 3 forced). Seeds: 0, 1, 2, 42, 0x0007_5EED_2026_0001, u64::MAX, and 101 (first free pick rocky), 107 (desert), 100 (ice), hard-coded after one run.
- `golden_values_bit_exact`: seed 42 forced per archetype, radius, gravity, rotation, tilt, star K, thickness compared by bits.
- `thread_counts_and_order_invariant`: 1, 2, 8 scoped threads with strided slices, forward and reversed, plus interleaved on 2; all bytes equal the main-thread result, which is also checked against the pinned hashes.

Plausibility review before pinning: seed 42 rocky r 0.54, g 5.16, rot 525 h, tilt 6.9, 6573 K; desert r 0.76, g 7.26, rot 32 h, tilt 27.8, thickness 0.207; ice r 0.54, g 4.10, rot 159 h, tilt 10.4. All inside the table ranges. Across the 36 profiles gravity ranged about 1.9 to 10.8 m/s2 (desert, radius up to 1.3 allows this); none out of range, no bug found.

Verify: `CARGO_TARGET_DIR=C:/development/gate-target cargo test --release -p planetary-core --test profile` -> 5 passed, 0 failed, 1 ignored.

## Deviations
None. Goldens are Windows x86_64; Linux/macOS confirmed by hosted CI later (ADR-0008), nothing pushed.

## Self-Check: PASSED
