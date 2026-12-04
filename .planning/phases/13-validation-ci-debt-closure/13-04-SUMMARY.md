---
phase: 13-validation-ci-debt-closure
plan: 04
subsystem: ci
tags: [ci, adr, macos, bench]
requires: []
provides:
  - ADR-0032 recording macOS goldens skip (DEBT-09) and non-blocking bench (DEBT-10)
affects: [docs, ci]
key-files:
  created:
    - docs/architecture/adr/0032-ci-macos-goldens-and-bench-policy.md
  modified:
    - docs/architecture/adr/README.md
    - docs/assumptions.md
    - docs/limitations.md
    - .github/workflows/ci.yml
decisions:
  - macOS image goldens are a documented skip; green macOS image-diff means not compared
  - bench job stays intentionally non-blocking; no active threshold
metrics:
  completed: 2026-12-03
---

# Phase 13 Plan 04: macOS goldens and bench policy Summary

ADR-0032 records both CI policy decisions with reason, CI behaviour and revisit condition, citing runs 46102820541, 46824334313 and 47038581849.

## Evidence
- `image-diff (macos-latest)` concluded success in all three runs; no `golden/macos` exists, and the test harness skips when `ARC_REQUIRE_*` are empty, so green means skipped. In 47038581849 (workflow_dispatch) the verify step was skipped by its `if`.
- `bench (non-blocking)` and its criterion step were green in all three runs; no variance data is obtainable.

## Deviations from Plan
- Step logs were not retrievable (`gh run view --log` errored) and job/step timestamps from the API are identical per run, so no durations or criterion variance are cited; the ADR says so. The decisions rest on job conclusions plus the harness skip logic.

## Changes
- ci.yml: three comments only (no job, step, name or condition change); YAML parses.
- `cargo test -p xtask --locked` passes.

## Self-Check: PASSED
