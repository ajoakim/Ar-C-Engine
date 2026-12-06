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

## Cross-Milestone Trends

### Process Evolution

| Milestone | Sessions | Phases | Key Change |
|-----------|----------|--------|------------|
| v1.2 | n/a | 4 | Offscreen image review per archetype |

### Top Lessons (Verified Across Milestones)

1. Accepting tech debt at close works only if it is written down; each milestone audit has carried items forward.
