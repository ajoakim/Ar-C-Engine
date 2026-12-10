# Phase 35: Honest end-to-end measurement and milestone close - Context

**Gathered:** 2026-12-10
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 35, REQUIREMENTS E2E-01..03, ADR-0047/0048/0049, `.planning/research/gpu-streaming-hitch.md`, `32-VERIFICATION.md`, `34-VERIFICATION.md`, project-conventions.

<domain>
## Phase Boundary
Measure the scripted descent on the local Arc B580 for CPU-only, `--gpu-gen detail`, `colour`, `cell` and `all`, cold and warm, on the cube topology (procedural) and the real dataset `target/earth/gebco-l6s`; report render-thread time per frame, hitches, tiles-to-detail latency, process CPU time (the worker pool is not otherwise timed) and peak working set; run the slow suites earlier phases skipped; decide defaults; close the milestone.
</domain>

<decisions>
## Implementation Decisions
- **Harness.** Extend `planetary-app/tests/gpu_stream_bench.rs` (already a `*_bench.rs`, may use `Instant`): rows selected by `GPU_BENCH_ROWS` (`cube|hex|dataset:cpu|detail|colour|cell|all`, `+` joins words), one process per row so a PowerShell driver reads `TotalProcessorTime` and `PeakWorkingSet64`. Worker CPU time is derived: process CPU of the row minus the CPU row of the same shape (a difference, not a per-thread reading); stated as such.
- **Defaults rule.** Every `--gpu-gen` path stays off unless the numbers show a win (lower render-thread time or lower total CPU, no hitches, no extra latency that is visible). The CPU mesh is still built and drawn first, so a win is not expected; if none, record it and say what would be needed.
- **Slow suites.** `cargo test --release` one crate at a time, `target/release` deleted afterwards (disk). Goldens that depend on debug float behaviour that fail in release are recorded, not edited.
- **Failures.** CPU is the truth: fix real bugs, otherwise document; never weaken a test.
- **Close.** As v1.5: audit file, archive, MILESTONES/RETROSPECTIVE by hand, local annotated tag v1.6, no push.
</decisions>
