# Phase 208: Star system data, Kepler solver, system clock

First phase of v1.46. Delivers SYS-01 to SYS-04. Data and math only: no rendering, no app flags, no change to
existing planet paths.

Decisions (user, 2026-12-31): compressed orbit distances with fast-travel; gas giants orbit-only first.
Constraints: types stay in the planetary extension (`check-deps`); ADR-0008 float bans (`banned_ops.rs`);
Sol is authored data, seeded systems come later. ADR: 0186 (0177-0185 not used by this phase).
