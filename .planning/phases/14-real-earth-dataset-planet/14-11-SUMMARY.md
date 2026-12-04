---
phase: 14-real-earth-dataset-planet
plan: "11"
subsystem: planetary-app tests, docs
tags: [goldens, validation, adr]
requires: [14-07, 14-08]
provides: [fixture payload hash goldens, 14-VALIDATION.md, ADR-0021 acceptance checklist]
key-files:
  created:
    - extensions/planetary/planetary-app/tests/dataset_goldens.rs
    - extensions/planetary/planetary-app/tests/golden/dataset_payload_hashes.txt
    - .planning/phases/14-real-earth-dataset-planet/14-VALIDATION.md
  modified:
    - docs/architecture/adr/0021-dataset-backed-planets.md
decisions:
  - ADR-0021 stays proposed; acceptance needs the human flight (14-14)
metrics:
  completed: 2026-12-03
---

# Phase 14 Plan 11: Goldens, validation map, ADR checklist Summary

FNV-1a hashes of 24 fixture-planet cell payloads per topology (cube and hex, 48 lines) are pinned and equal at 1 and 4 workers; 14-VALIDATION.md and an ADR-0021 acceptance checklist are written.

## Verification run
`cargo test --release -p planetary-app --test dataset_goldens`: 1 passed (twice; first run created the golden with `ARC_UPDATE_GOLDENS=1`, second compared). Nothing else was run.

## Deviations
- The hash is an inline FNV-1a 64 (the repo has no hasher in planetary-app dev-deps; sha2 is only in planetary-bake), no new dependency. The `payloads` helper is copied from `dataset_planet.rs` since test files cannot share it.
- Golden created via the `ARC_UPDATE_GOLDENS=1` convention of atmosphere_ring.rs; first-ever generation, not a regeneration to pass a failure.
- Payload version is whatever the code emits now (plan says v6; not independently checked).
- VALIDATION rows for DATA-05 and DATA-08 reference plans 14-10 and 14-09, which are not executed; ADR checklist marks them open. Test commands in the VALIDATION table were not individually run by me (except dataset_goldens).
- ROADMAP 14-11 box ticked.

## Self-Check: PASSED (files exist, golden test green)
