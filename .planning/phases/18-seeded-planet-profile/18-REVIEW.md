---
phase: 18-seeded-planet-profile
reviewed: 2026-12-05T00:00:00Z
depth: standard
files_reviewed: 7
files_reviewed_list:
  - extensions/planetary/planetary-core/src/profile/mod.rs
  - extensions/planetary/planetary-core/src/profile/stream.rs
  - extensions/planetary/planetary-core/src/profile/table.rs
  - extensions/planetary/planetary-core/tests/profile.rs
  - extensions/planetary/planetary-core/src/lib.rs
  - extensions/planetary/planetary-app/src/lib.rs
  - extensions/planetary/planetary-core/src/lod/caster.rs
findings:
  critical: 0
  warning: 3
  info: 5
  total: 8
status: issues_found
---

# Phase 18: Code Review Report

**Reviewed:** 2026-12-05
**Depth:** standard
**Files Reviewed:** 7
**Status:** issues_found

## Summary

The profile code is deterministic by construction. It uses only integer hashing (`layer_seed`, `splitmix64`, `unit_f64`) and IEEE `+ - * /` on f64. There is no `HashMap`, no `mul_add` and no transcendental function. Each parameter reads its own stream, and the archetype stream is read only when no archetype is forced. The weighted pick clamps to `TOTAL_WEIGHT - 1`, so there is no overflow or out-of-bounds access. Rust does not contract `a*b+c` into FMA, so the float paths are bit-stable. `to_bytes` has a fixed 124-byte length and uses `to_bits` little-endian. `-0.0` and NaN cannot occur because all ranges start at `+0.0` or above.

`cargo test --release -p planetary-core` passes in full, including `banned_ops`. There are no blockers. The warnings are weak or tautological tests and reduced coverage in the caster test change.

## Warnings

### WR-01: Tautological and fragile assertion in `mass_gravity_formula_and_star_colour_ends`

**File:** `extensions/planetary/planetary-core/src/profile/mod.rs:276`
**Issue:**
- `(d - 0.6..=d + 1.0).contains(&d)` is always true for any finite `d`, so it checks nothing. It looks intended to check the density range (0.6..=1.0 for Desert).
- `p.mass_earth == d * (r*r*r)` with `d = mass / r^3` is a round-trip through division. It only holds for seed 5 because the rounding happens to agree. It is not guaranteed, so it is brittle if the table or seed changes.
- Mass is never actually checked against the density range.

**Fix:**
```rust
let s = spec_for(Archetype::Desert);
let d = p.mass_earth / (r * r * r);
assert!(d >= s.density_earth.0 * (1.0 - 1e-12) && d <= s.density_earth.1 * (1.0 + 1e-12));
```
Replace the equality with a relative tolerance, or recompute `mass` from `stream_range` for the density stream and compare bit-exact.

### WR-02: Caster conservativeness test lost low-altitude coverage in ca433da

**File:** `extensions/planetary/planetary-core/src/lod/caster.rs:83`
**Issue:**
- Altitude sampling changed from log-uniform over 50 m to 2000 km (about 28% of samples below 1 km) to `50 + 2e6*u^3` (about 8% below 1 km). The test exists to prove the relaxed frustum never drops a needed caster.
- The change was made to satisfy `banned_ops` (`powf`, `cbrt`, `tan`). It silently shifted the test toward high altitudes, where the app rarely casts shadows from near-ground terrain.
- Receiver sampling also changed from `cbrt` (uniform in volume) to uniform in radius, which is denser near the eye. The fov range changed too.
- ADR-0029 still cites the old figure ("0 misses in 16000 caster checks"), which is no longer what the test measures.

**Fix:** Keep banned ops out of the test but restore the distribution, for example `alt = 50.0 * (1.0 + 40_000.0 * u^4)` or a two-bucket sampler with half the cases below 5 km. Raise the iteration count if needed. Update the ADR-0029 numbers to match the rerun.

### WR-03: `to_bytes` masks an unknown archetype as index 0

**File:** `extensions/planetary/planetary-core/src/profile/mod.rs:123-127`
**Issue:** `.position(..).unwrap_or(0)` encodes an archetype missing from `ALL` as `RockyAirless`. Adding a variant to the enum but not to `ALL` would silently produce wrong canonical bytes, and the goldens would not flag it for that variant. This is the canonical golden encoding, so a silent fallback is the wrong default.

**Fix:** Add `const fn index(self) -> u8` with an exhaustive `match`, and use it in `to_bytes`, the tests and `dump`. A missing variant then fails to compile.

## Info

### IN-01: Dead production code and duplicated formula

**File:** `extensions/planetary/planetary-core/src/profile/stream.rs:62-74`
**Issue:** `stream_unit2` and `stream_range` are used only by tests. `derive` (mod.rs:160-167) re-implements the same `lo + (hi - lo) * unit` and the same seed/splitmix path through its own closures. The `range_formula` test therefore checks a function the real path does not call. `stream_unit2` has no caller at all.

**Fix:** Have `derive` call `stream_unit` and `stream_range` (with the override handled at the seed level), or delete the unused helpers and their tests.

### IN-02: Tests that cannot fail on logic regressions

**File:** `extensions/planetary/planetary-core/tests/profile.rs:267-323`
**Issue:**
- `thread_counts_and_order_invariant` calls a pure function with no shared state. It cannot fail unless the function becomes non-pure. It is cheap and acceptable, but it adds no coverage over `golden_hashes`.
- The golden hashes and values were generated by the code under test on one platform (Windows x86_64). They detect drift but not correctness. The cross-platform claim is unverified (the test comment says "pending hosted CI").

**Fix:** None required. Record in the ADR that the cross-platform guarantee is by construction and not yet verified on Linux or macOS.

### IN-03: Test hook in the public API; archetype stream independence untested

**File:** `extensions/planetary/planetary-core/src/profile/mod.rs:106-115`
**Issue:** `from_seed_with_stream` is `pub` and only `#[doc(hidden)]`. `independence` always forces the archetype, so it never exercises the stream that picks the archetype. It also skips `ProfileParam::Archetype` entirely (tests/profile.rs:60).

**Fix:** Gate the hook with `#[cfg(any(test, feature = "test-hooks"))]`, or accept the leak and document it. Add one assertion that overriding the Archetype stream changes only `archetype` and the fields derived from it.

### IN-04: Docs disagree on which operations are used

**File:** `extensions/planetary/planetary-core/src/profile/stream.rs:5` vs `extensions/planetary/planetary-core/src/profile/mod.rs:2`
**Issue:** stream.rs says the arithmetic is `+ - *`. mod.rs says `+ - * /`. `star_colour` and `unit_f64` divide or multiply by constants. Division is IEEE-exact and fine, but the comments should agree.

**Fix:** Say `+ - * /` in both places.

### IN-05: Hard-coded seeds not verified by a test

**File:** `extensions/planetary/planetary-core/tests/profile.rs:7-8`
**Issue:** `SEEDS` entries `101, 107, 100` are hard-coded as "first seed >= 100 per archetype". Nothing checks this. If the table or stream version changes, the goldens fail, but the coverage claim (all three archetypes are exercised by the free pick) can quietly lapse.

**Fix:** Add a test asserting that the free pick over `SEEDS` covers all of `Archetype::ALL`.

---

_Reviewed: 2026-12-05_
_Reviewer: Claude (gsd-code-reviewer)_
_Depth: standard_
