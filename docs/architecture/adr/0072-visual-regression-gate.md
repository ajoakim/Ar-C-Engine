# ADR-0072: Visual regression gate for the reference sheet

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: REG-01..03 / v1.10 Phase 57
- Related: ADR-0032, ADR-0062, ADR-0068, ADR-0071

## Context

Phases 52 to 56 made the reference sheet look photographic, but nothing guarded the look: its GPU image had no golden (none can be made for Linux from a Windows machine), CPU and GPU were only compared with each other, and a regeneration left no way to see what moved.

## Decision

1. **Tolerance-based reference, not a per-OS golden.** The GPU image of the reference sheet on the software adapter is compared with the shared CPU golden (the CPU twin is platform independent and the GPU twin is held to it by parity), with the relief bound of ADR-0071. This works on every OS that has a software adapter without a per-OS file, so the open item of a missing Linux golden for this sheet does not exist. Starter, relief and model keep their per-OS goldens.
2. **Negative controls inside the test.** Nine sheet changes and one GPU change that a person would see (ambient, exposure metering, light direction, depth mode, self-shadow, projection, environment, filter, swapped materials) must fail the same `gate` function; the unchanged CPU image must equal the golden. The controls ran in the first version and caught a wrong control: a bare exposure change passes because the sheet meters its exposure (kept as a comment, not a skip).
3. **One regeneration path.** `scripts/update-lab-goldens.sh` runs a single test that rewrites all lab goldens (the old per-golden update branch was removed so two tests cannot race) and writes a contact sheet (old, new, difference times 8 per golden). A failed gate writes the same panel for the failing image. CI: the existing image-diff job already runs `gpu_lab`; the manual update step now runs the same test, and `target/image-diff` is already uploaded.
4. The gate lives in `gpu_lab.rs` rather than a new test file to share the loaders, `Delta` and golden helpers; a second file would have duplicated them.

## Consequences and limits

- The gate bound is a tolerance: a change that moves fewer than three pixels by more than 2 levels, or the whole picture by less than 0.01 level on average, passes. That is deliberate (it is the CPU's own noise floor, ADR-0068) and the controls show that every visible change is far outside it (the smallest, ambient 10 percent, moves 34 thousand pixels).
- The GPU side was only run on WARP and one hardware adapter here; the Linux lavapipe result is for CI to confirm.
- In a debug CI build the gate renders ten 480 x 480 sheets on the CPU; no timing is asserted.
