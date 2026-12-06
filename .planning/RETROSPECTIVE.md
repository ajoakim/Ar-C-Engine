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

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v1.2 | n/a | 4 | Offscreen image review per archetype |
| v1.3 | n/a | 3 | Bit-exact baselines before each migration; partial requirements marked partial |

### Top Lessons (Verified Across Milestones)

1. Accepting tech debt at close works only if it is written down; each milestone audit has carried items forward.
