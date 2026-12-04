---
phase: 14-real-earth-dataset-planet
plan: "07"
subsystem: planetary-bake
tags: [licences, data, requirements]
requires: [14-05]
provides: [THIRD_PARTY_DATA.md, licences test, DATA-01..09 definitions]
key-files:
  created: [THIRD_PARTY_DATA.md, extensions/planetary/planetary-bake/tests/licences.rs]
  modified: [.planning/REQUIREMENTS.md, .planning/ROADMAP.md]
requirements-completed: [DATA-06]
completed: 2026-12-03
---

# Phase 14 Plan 07: Dataset licence record Summary

THIRD_PARTY_DATA.md records all 10 catalogue sources (GEBCO 2026 ice, BMNG 2 km, eight BMNG 500 m pieces) with test-enforced catalogue consistency and a git guard against tracked packs/rasters.

## Commits
- 40fd883 THIRD_PARTY_DATA.md
- 00af3c5 licences.rs test, DATA-01..09 in REQUIREMENTS.md

## Deviations
- The plan's "expose a read-only accessor if absent": `CATALOG` is already `pub`, none added.
- Fixture generator: it is the builder test `committed_fixture_matches_builder_and_reads_back` (`UPDATE_FIXTURE=1`), a synthetic polynomial field; recorded as such. Fixture is about 4 KB, not "no data" of real origin.
- DATA-01..03 ticked and Complete, DATA-04..09 Pending, per the CONTEXT Delivered table. Coverage totals in REQUIREMENTS.md were left untouched (not part of the plan).
- STATE.md was not touched (instruction: no advance-plan; parallel executors).

## Unverified
No publisher pages were re-fetched; licence facts come from the repo catalogue and the research file (2026-11-28). GEBCO 2026 terms text was not separately read (research verified the 2024 terms page). HydroSHEDS, AW3D30 and GSHHG terms are unverified, as recorded in the file. GEBCO has no pinned SHA-256.

## Self-Check: PASSED
Tests `licences` (2) pass; files and commits exist.
