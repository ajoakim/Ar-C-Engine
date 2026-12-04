---
phase: 2
slug: foundation-core-jobs-diagnostics-precision
status: audited
nyquist_compliant: true
wave_0_complete: true
created: 2026-11-25
---

# Phase 2 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (libtest); unit tests in-crate plus `tests/` integration per crate |
| **Config file** | none |
| **Quick run command** | `cargo test -p engine-math -p engine-diagnostics -p engine-jobs -p engine-core` |
| **Full suite command** | `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo xtask check-deps` |
| **Estimated runtime** | ~60 seconds |

## Sampling Rate

- **After every task commit:** quick run for the touched crate
- **After every plan wave:** full suite command
- **Before `/gsd-verify-work`:** full suite green
- **Max feedback latency:** 120 seconds

## Per-Task Verification Map

| Req | Behavior | Test Type | Automated Command | File Exists |
|-----|----------|-----------|-------------------|-------------|
| CORE-01 | all 25 lifecycle transition pairs: legal ok, illegal Err | unit | ✅ (green 2026-12, Phase 13) |
| CORE-02 | RON config parse, bad RON errors, module dep order/cycle/missing | unit | ✅ (green 2026-12, Phase 13) (two runs, 9+8 tests) |
| CORE-04 | priority order (1 worker), FIFO in class, cancel queued dropped, cancel running observed, shutdown joins | unit/integration | ✅ (green 2026-12, Phase 13) |
| CORE-05 | span timing via scoped subscriber, FrameStats frame time > 0, duplicate init errors | unit | ✅ (green 2026-12, Phase 13) |
| WORLD-02 | frame conversion round trip, cross-frame delta | unit | ✅ (green 2026-12, Phase 13) |
| WORLD-04 | 6.4e6 m rebase round trip within 1e-8 m; repeated rebases bounded drift | unit | ✅ (green 2026-12, Phase 13) |

## Wave 0 Requirements

- [x] Workspace deps added to root Cargo.toml and per-crate manifests
- [x] Test modules in the four crates
- [x] Optional lifecycle integration test in engine-core (fake module, jobs, diagnostics)

## Manual-Only Verifications

All phase behaviors have automated verification.

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 120s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** audited 2026-12 (Phase 13)
