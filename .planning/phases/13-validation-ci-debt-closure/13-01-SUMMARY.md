---
phase: 13-validation-ci-debt-closure
plan: 01
subsystem: ci
tags: [cargo-deny, sha2, lockfile]
requires: []
provides: [cargo-deny green on live index]
affects: [Cargo.toml, Cargo.lock]
key-files:
  modified: [Cargo.toml, Cargo.lock]
requirements: [DEBT-10]
completed: 2026-12-03
---

# Phase 13 Plan 01: sha2 yanked fix Summary

Bumped workspace `sha2` floor to 0.11.3 and updated the lockfile; `cargo deny check bans licenses sources advisories` now exits 0.

## Verification
- `cargo check -p planetary-bake --locked` ok; `cargo test -p planetary-bake --locked` all pass.
- cargo deny 0.22.1: advisories/bans/licenses/sources ok.
- Negative fixture (`wgpu-winit-misplaced`, check bans) fails as required (exit 2).

## Deviations from Plan
**1. [Rule 3 - Blocking] pin-project-lite 0.2.18 also yanked**
- Found during: Task 2 (deny advisories failed on yanked pin-project-lite).
- Fix: `cargo update -p pin-project-lite` (0.2.18 -> 0.2.19, lockfile checksum only). No deny exception added.
- Commit: single task commit (see git log, `fix(13-01)`).

The lockfile diff is therefore sha2 + pin-project-lite only (6 changed lines).

Nothing pushed. No STATE.md/ROADMAP changes made by this executor (per orchestrator instruction).
