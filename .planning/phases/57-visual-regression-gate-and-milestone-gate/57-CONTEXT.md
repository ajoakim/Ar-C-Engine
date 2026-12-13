# Phase 57: Visual regression gate and milestone gate - Context

**Gathered:** 2026-12-12
**Status:** Executed
**Mode:** Autonomous run; ROADMAP Phase 57, REQUIREMENTS REG-01..03, ADR-0068/0071, `.github/workflows/ci.yml` image-diff job.

<domain>
## Phase Boundary
`conventional-3d` `tests/gpu_lab.rs`, `scripts/update-lab-goldens.sh`, the CI update step, `docs/visual-regression-gate.md`, ADR-0072, the milestone gate run and the v1.10 close.
</domain>

<decisions>
- Tolerance-based reference: the GPU image of the reference sheet on the software adapter against the shared CPU golden (platform independent), so no per-OS golden of this sheet is needed and no Linux golden is missing for it.
- Negative controls are in the same test file and use the same `gate` function; a control that passes the gate fails the test.
- One regeneration path (a single test, `scripts/update-lab-goldens.sh`) writing a contact sheet (old, new, difference x 8); the old per-test update branch was removed to avoid races.
- Reuse the existing `image-diff` job (the gate is inside the `gpu_lab` step it already runs) and its `target/image-diff` artifact upload; no new job.
</decisions>

<deferred>
A Linux per-OS golden for the reference sheet (not needed by the gate), pixel-perceptual metrics (SSIM), a CI job that runs the gate in release.
</deferred>
