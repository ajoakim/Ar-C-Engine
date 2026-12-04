---
phase: 1
slug: workspace-toolchain-guardrails
status: audited
nyquist_compliant: true
wave_0_complete: true
created: 2026-11-25
---

# Phase 1 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (libtest) |
| **Config file** | rust-toolchain.toml, deny.toml |
| **Quick run command** | `cargo test -p xtask` |
| **Full suite command** | `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo xtask check-deps && cargo deny check bans licenses` |
| **Estimated runtime** | ~60 seconds |

## Sampling Rate

- **After every task commit:** `cargo test -p xtask` and `cargo check --workspace`
- **After every plan wave:** full suite command
- **Before `/gsd-verify-work`:** full suite green locally (CI green on both OSes once hosted)
- **Max feedback latency:** 120 seconds

## Per-Task Verification Map

| Req | Behavior | Test Type | Automated Command | File Exists |
|-----|----------|-----------|-------------------|-------------|
| WS-01 | Pinned toolchain active; workspace builds | smoke | ✅ (green 2026-12, Phase 13) (`cargo --version` 1.99.0; `cargo build --workspace --locked`) |
| WS-01 | rust-version >= 1.95, edition 2024 on all members | unit | ✅ (green 2026-12, Phase 13) |
| WS-02 | Real workspace passes layer rules | unit | ✅ (green 2026-12, Phase 13) |
| WS-02 | Dependency doc lists every crate | unit | ✅ (green 2026-12, Phase 13) |
| WS-03 | core→extension violation detected | negative | ✅ (green 2026-12, Phase 13) |
| WS-03 | wgpu/winit misplacement detected | negative | ✅ (green 2026-12, Phase 13) |
| WS-03 | cargo-deny passes | CI | ✅ (green 2026-12, Phase 13) (`bans ok, licenses ok`; also CI and plan 13-01) |
| WS-04 | ADR template and ADR-0001 present with required sections | unit | ✅ (green 2026-12, Phase 13) |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

## Wave 0 Requirements

- [x] `xtask/` crate with `check_deps` library fn and tests
- [x] `xtask/fixtures/*` violating mini-workspaces (excluded from workspace)
- [x] `.cargo/config.toml` alias for `cargo xtask`
- [x] cargo-deny install (user-level `cargo install cargo-deny --locked`)

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| CI matrix passes on ubuntu + windows | WS-01, WS-03 | Needs hosted GitHub Actions | Push and check the workflow run |

## Validation Sign-Off

- [x] All tasks have `<automated>` verify or Wave 0 dependencies
- [x] Sampling continuity: no 3 consecutive tasks without automated verify
- [x] Wave 0 covers all MISSING references
- [x] No watch-mode flags
- [x] Feedback latency < 120s
- [x] `nyquist_compliant: true` set in frontmatter

**Approval:** audited 2026-12 (Phase 13)
