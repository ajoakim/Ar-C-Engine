---
phase: 14-real-earth-dataset-planet
plan: "06"
subsystem: planetary-dataset / planetary-app telemetry
tags: [telemetry, tile-cache, missing-tile, DATA-04]
requires: [14-05]
provides: ["HeightProvider::stats / Dataset::stats", "8 ds_* perf CSV columns", "tests/dataset_streaming.rs"]
key-files:
  created:
    - extensions/planetary/planetary-app/tests/dataset_streaming.rs
  modified:
    - extensions/planetary/planetary-core/src/heights.rs
    - extensions/planetary/planetary-core/src/lib.rs
    - extensions/planetary/planetary-dataset/src/reader.rs
    - extensions/planetary/planetary-dataset/src/colour.rs
    - extensions/planetary/planetary-dataset/src/water.rs
    - extensions/planetary/planetary-dataset/src/lib.rs
    - extensions/planetary/planetary-app/src/telemetry.rs
    - extensions/planetary/planetary-app/src/lib.rs
requirements-completed: [DATA-04]
completed: 2026-12-03
---

# Phase 14 Plan 06: Tile cache telemetry and missing-tile tests Summary

Per-layer tile cache counters (height, colour, water hits and misses, resident bytes, missing lookups) now flow from `Dataset::stats()` through the terrain's height provider into `FrameSample` and eight new trailing CSV columns (`ds_height_hits` ... `ds_missing_lookups`; zero on procedural planets). App-level tests prove the missing-tile fallback on the committed fixture.

## Commits
- 1203046 feat(14-06): dataset cache stats in telemetry CSV
- be35b65 test(14-06): fixture streaming and missing-tile tests

## Tests
- tiny cache (1 byte) vs 256 MiB: identical drawn cut on both topologies, more height misses with the tiny cache, resident bytes > 0.
- one level-1 tile removed: parent serves it, `missing_lookups == 0`, descent runs, payloads of cells on other faces byte-identical to the intact pack.
- whole +X face removed (descent starts over it): no panic or frame error, `missing_lookups > 0` on both topologies.
- real pack (`target/earth/gebco-l6s`) descent reports cache activity; skips with a message when absent.
- telemetry, sdk_only, planetary-dataset and planetary-core suites pass; clippy `-D warnings` and fmt clean.

## Deviations from Plan
1. **[Rule 3 - Blocking] planetary-core touched.** The app only holds `Arc<dyn HeightProvider>` (`DatasetHeights.0`), not a `Dataset`, so `Dataset::stats()` cannot be called directly. Added `DatasetStats` (flat Copy struct) and a default `HeightProvider::stats()` to `planetary-core/src/heights.rs` (re-exported from planetary-dataset); `Dataset` overrides it. Files outside the plan's list: `planetary-core/src/{heights,lib}.rs`, `colour.rs`, `water.rs` (the colour and water layers needed `cache_stats()`/`cache_bytes()` accessors for per-layer counters).
2. **Missing-tile semantics follow the code.** `missing_lookups` counts only lookups with no tile at any level, so one missing finest tile (served by its parent) does not increment it; the test asserts 0 there and uses a removed whole face for the counter case.
3. **Payload equality is asserted for the one-tile case only.** Removing a whole face also changes index-wide values (height extent) and shifts a few vertices of cells on other faces (observed on the +Z and -Z cells), so that case asserts only no-error plus the counter.
4. Colour counters sum the day and water colour layers.

## Known limits
- The one-time warning is asserted through the counter only (per plan), not stderr.
- Real-pack test ran against `target/earth/gebco-l6s` as present locally; not re-run on other machines.

## Self-Check: PASSED
