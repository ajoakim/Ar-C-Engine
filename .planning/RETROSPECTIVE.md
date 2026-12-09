# Project Retrospective

*A living document updated after each milestone. Lessons feed forward into future planning.*

## Milestone: v1.2 - Planet Generator

**Shipped:** 2026-12-06
**Phases:** 4 | **Plans:** 18

### What Was Built
- Seeded `PlanetProfile::from_seed` with golden tests and ADR-0033
- `--planet-seed` / `--archetype` selection and an offscreen review routine
- Rocky airless, desert and ice archetypes with crater and ridge layers

### What Worked
- Profile and goldens first with no rendering, then one archetype at a time reviewed from offscreen images
- Later archetypes did not regress earlier goldens

### What Was Inefficient
- Phases 18-21 shipped without Nyquist VALIDATION files and 19-21 without code review
- Image goldens are per-machine, so only the CPU hash golden is portable

### Patterns Established
- Archetype = profile row + palette column + terrain layers, reviewed offscreen before the next one

### Key Lessons
1. Run the hosted Linux/macOS golden check before closing a determinism requirement.
2. Keep specialised additions out of `crates/`; the one ice specular exception needed extra gate tests.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.3 - Renderer foundations

**Shipped:** 2026-12-06
**Phases:** 3 | **Plans:** 15

### What Was Built
- Render graph with 13 declared passes, lifetimes, flags and per-pass GPU timing (ADR-0034)
- Capability negotiation, compute framework, parity harness and timestamp profiler with CPU fallback (ADR-0035)
- Instancing, GPU cull to indirect draws, benchmarked multi-draw (left off), HZB occlusion, 100k instances in one draw (ADR-0036)

### What Worked
- Bit-exact baselines captured before touching `src`, re-run after every migration; no golden moved through three phases
- Benchmark before default: multi-draw was measured and left unused
- Executor rendered and viewed PNGs before closing each phase

### What Was Inefficient
- GRAPH-02 pooling and PROF-01 internals were left partial to protect goldens, so two requirements close partial
- Goldens are exact hashes from one machine; the windowed example was never run
- No VALIDATION.md or code review for phases 22-24, and SUMMARY files without requirements-completed frontmatter weaken the 3-source audit
- Phase 24 planned without researcher and plan-checker agents

### Patterns Established
- Parity harness: seeded CPU function vs GPU twin on the software adapter with a tolerance table
- Every GPU path off by default, with a CPU fallback and an all-optional-features-off device test

### Key Lessons
1. Do not tick a requirement whose realisation is partial; mark it partial and name the follow-up.
2. Write requirements-completed frontmatter in SUMMARY files so the audit's third source is real.
3. Run the windowed example once before closing a phase that adds flags to it.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.4 - Lighting and atmosphere

**Shipped:** 2026-12-06
**Phases:** 4 | **Plans:** 23

### What Was Built
- Light model, cascaded and contact shadows, planetary sun and shadow feed (ADR-0037)
- Clustered lights in compute, shadowed local lights, GTAO and baked probe ambient (ADR-0038, ADR-0039)
- TAA with upscaling, weighted blended OIT, tone-map, LUT grade and auto-exposure (ADR-0040, ADR-0041)
- Generic atmosphere with compute tables, aerial perspective and froxel fog (ADR-0042, ADR-0043)

### What Worked
- Every pass flagged, timed and off by default, with a CPU twin or reference; existing goldens stayed unchanged through four phases
- Executors rendered and viewed PNGs before closing requirements
- Two requirements were marked partial in the verification instead of being ticked

### What Was Inefficient
- The new HDR and compute GPU tests skip on CI software and paravirtual adapters, so only the local GPU runs them
- Review was on synthetic scenes (edges, pillars, one AO scene); the sky-view table was built but never consumed; fog and atmosphere never rendered together
- Still no VALIDATION.md, code review or SUMMARY frontmatter for phases 25-28 (same gap as v1.3); the CI-skip fixes for the instancing test were bolted on mid-milestone
- `gsd-sdk query milestone.complete` produced wrong counts and accomplishments again and had to be rewritten by hand

### Patterns Established
- Pass chain per feature: CPU reference, compute or shader twin, parity test on the software adapter, flag, per-pass timing, ADR
- Verification table names limits next to each requirement so the audit can mark partial honestly

### Key Lessons
1. Add a CI hardware lane or a software-adapter variant before adding GPU tests that skip there; otherwise the gate is local only.
2. Do not build a table nobody reads; wire a consumer or leave it out until one exists.
3. Render the combined case (fog over sky, AO with lit pass) once before ticking the composition requirement.
4. Write SUMMARY frontmatter at execution time; two milestones in a row lack it.

### Cost Observations
- Not recorded for this milestone.

---

## Milestone: v1.5 - GPU generation and streaming

**Shipped:** 2026-12-08
**Phases:** 4 | **Plans:** 20

### What Was Built
- Versioned GPU-decodable tile payload, decode kernel and slot residency in the compute framework (ADR-0044)
- GPU terrain detail and normals kernel with a parity table and a recorded benchmark verdict (ADR-0045)
- GPU colour synthesis from one shared rule table, per-adapter output format, generic tile-array API (ADR-0046)
- Non-blocking promotion-on-ready streaming stage, hitch and latency harness, flags and parity gate (ADR-0047)

### What Worked
- CPU stays the truth: goldens, caches and collision were unchanged across all four phases
- Measuring before defaulting: the benchmark and hitch harness gave an honest "no win" and all paths stayed off
- A pinned wait-count guard and fake-host tests proved the no-blocking rule without needing a GPU
- Parity table with SKIP-path checking kept skipped tests from reading as passes

### What Was Inefficient
- The milestone goal (fewer hitches, lower worker cost) was not met: the CPU still builds every cell, so the GPU only rewrites vertices after a fence
- Three consumers were left unbuilt: decode in the cell path, colour in the draw path, morph targets and uv on the GPU; kernels exist with nothing reading them (same lesson as the v1.4 sky-view table)
- Phase 30 closed with one-line SUMMARY files and no VERIFICATION.md; still no VALIDATION.md, code review or SUMMARY frontmatter
- WARP skips detail parity and CI cannot run the hardware tests, so the parity evidence is a local run
- `gsd-sdk query milestone.complete` gives wrong stats, so this entry was written by hand again

### Patterns Established
- Kernel family template: CPU twin, per-field tolerance table, parity test with a SKIP path, named dispatch timing, row in the parity table
- Non-blocking GPU work: submit a budgeted batch, poll the fence each frame, promote only when ready, fall back to CPU on loss
- Flag defaults decided by a recorded verdict, not by feasibility

### Key Lessons
1. Plan the consumer with the producer; a kernel with no reader cannot win an end-to-end benchmark.
2. Check that the CPU work a GPU path replaces is actually removed, or the best case is parity.
3. Write a VERIFICATION.md for every phase, including ones whose evidence lives in an ADR.
4. Put a hardware lane in CI before relying on hardware-only parity tests.

### Cost Observations
- Not recorded for this milestone.

---

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v1.2 | n/a | 4 | Offscreen image review per archetype |
| v1.3 | n/a | 3 | Bit-exact baselines before each migration; partial requirements marked partial |
| v1.4 | n/a | 4 | CPU reference plus flag plus timing plus ADR per pass; limits stated in the verification table |
| v1.5 | n/a | 4 | Recorded verdict decides each GPU default; non-blocking promotion-on-ready; parity table with SKIP checks |

### Top Lessons (Verified Across Milestones)

1. Accepting tech debt at close works only if it is written down; each milestone audit has carried items forward.
