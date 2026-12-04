---
phase: 3
slug: platform-render-backend-vertical-slice
status: audited
nyquist_compliant: true
wave_0_complete: true
created: 2026-11-25
---

# Phase 3 — Validation Strategy

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (libtest) |
| **Quick run command** | `cargo test -p engine-render -p engine-platform` |
| **Full suite command** | `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings && cargo xtask check-deps && cargo deny check` |
| **Estimated runtime** | ~90 seconds |

## Sampling Rate

- **After every task commit:** `cargo test -p <touched crate>` plus clippy
- **After every plan wave:** full suite command
- **Before `/gsd-verify-work`:** full suite green + manual triangle smoke run
- **Max feedback latency:** 180 seconds

## Per-Task Verification Map

| Req | Behavior | Test Type | Automated Command | File Exists |
|-----|----------|-----------|-------------------|-------------|
| REND-01 | NullBackend records frame; rejects invalid handle | unit | ✅ (green 2026-12, Phase 13) |
| REND-01 | wgpu/winit not outside designated crates | static | `cargo xtask check-deps && cargo deny check bans` | ✅ (re-run green 2026-12: check-deps OK 22 packages, bans ok) |
| REND-01 | wgpu backend constructs and draws | manual/ignored | Manual: needs GPU/display; covered by the CI image-diff job (lavapipe/WARP) and Phase 3 human verification in 03-VERIFICATION.md |
| REND-02 | winit key/mouse → InputEvent mapping | unit | ✅ (green 2026-12, Phase 13) |
| REND-02 | Window opens and receives input | manual | Manual: needs GPU/display; covered by Phase 3 human verification in 03-VERIFICATION.md |
| REND-03 | extract() output camera-relative and geometry-agnostic | unit | ✅ (green 2026-12, Phase 13) |
| REND-03 | graph topo sort, cycle/missing-resource errors | unit | ✅ (green 2026-12, Phase 13) |
| WORLD-03 | camera at 6.4e6 m, sub-mm stability, naive f32 contrast | unit | ✅ (green 2026-12, Phase 13) |
| CORE-03 | SDK-only app compiles; headless frame via null backend | integration | ✅ (green 2026-12, Phase 13) |

## Wave 0 Requirements

- [x] `crates/engine-render/tests/precision.rs`, null backend, graph and extract tests
- [x] `crates/engine-platform` input-translation tests (no window needed)
- [x] `crates/engine-sdk/tests/headless.rs` with NullBackend
- [x] Workspace deps added and `cargo deny check` run on the real workspace (`cargo deny check bans licenses` green 2026-12; also plan 13-01 and CI)

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Window opens, triangle renders, input events received | REND-01, REND-02 | Needs display + GPU | `cargo run -p engine-sdk --example triangle` |

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] No 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** audited 2026-12 (Phase 13)
