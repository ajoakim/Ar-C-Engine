# ADR-0050: End-to-end GPU generation verdict and defaults

- Status: accepted
- Date: 2026-12-10
- Requirement/Phase: E2E-01, E2E-02 / v1.6 Phase 35
- Related: ADR-0045, ADR-0047, ADR-0048, ADR-0049; measurements in `.planning/research/gpu-e2e-measurement.md`

## Context

v1.5 and v1.6 built GPU paths for tile decode, terrain detail and normals, colour tiles and cell attributes (uv and morph targets), each parity-tested against its CPU twin, with the rule that a path defaults on only if a recorded benchmark shows a win.

## Decision

Every `--gpu-gen` word (`decode`, `detail`, `colour`, `cell`, `all`) stays off by default; the CPU fallback and `ARC_GPU_CAPS=none` are unchanged. No flag, default or document of behaviour changed in Phase 35.

Evidence (Intel Arc B580, Vulkan, release, scripted descent of 520 frames at 60 Hz, cold and warm, procedural cube and the real `gebco-l6s` dataset, two passes):

- Render-thread time per frame is equal or 0.1 to 0.4 ms higher than CPU-only on every GPU row (cube 2.4 to 2.5 ms CPU, 2.7 to 3.0 ms GPU rows; dataset 1.6 to 1.7 ms CPU, 1.7 to 2.0 ms GPU rows).
- Process CPU time, which includes the worker pool, does not fall: equal within noise on the cube (24.3 to 26.7 s against 24.8 s), 6 to 9 % higher on the dataset for one word and 23 % higher for `all` (91 s against 74 s). GPU-built cells do not save CPU work because the worker still builds the CPU mesh and prepares the kernel inputs (ADR-0049).
- Latency to GPU data is 2 frames on cube detail and cell, 14 to 45 frames on the dataset, and 15 frames on cube `all`; the CPU mesh is drawn from the first frame, so no path shortens time to detail.
- Peak working set is within 3 to 7 % of CPU-only; stage resident bytes stay under 14 MB of the 64 MiB budget.
- No path paced a hitch, fell back or blocked (waits 0).
- The slow suites passed in release on the hardware adapter (see `35-VERIFICATION.md`), so correctness is not the reason for staying off.

## Consequences

The GPU generation work is complete as opt-in infrastructure and not a performance feature. A default-on path needs, in order: dropping the CPU mesh build and parent sampling for promoted cells, a pack that stores the quantised payload with a cross-tile bicubic kernel (decode consumer), per-fragment colour sampling, and larger promotion budgets while descending (only 36 to 41 dataset cells were promoted in a descent). These stay in the backlog (999.35 successor). Hex has no kernels.

## Alternatives considered

Enabling `detail` by default because its cube latency is 2 frames and it hitches no more than CPU: rejected, render-thread time is higher and CPU time is not lower, so there is nothing to gain for the risk of a second code path.
