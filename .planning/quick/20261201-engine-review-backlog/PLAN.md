# Quick: engine architecture review and backlog

Docs-only task. Record an internal engine architecture review as a public research document, file the resulting candidates as backlog items, and correct a stale section of the advanced roadmap.

Plan
1. Verify each review claim against the code (render graph, clock, jobs, assets, spatial index, input, diagnostics, overlay rules).
2. Write `.planning/research/engine-architecture-review.md` (top ten findings first, then by subsystem, with priority, size and home).
3. Add backlog entries 999.16 to 999.33 to `.planning/ROADMAP.md`, cross-referencing 999.3-999.15.
4. Rewrite the stale render and GPU state paragraph in section 0 of `advanced-engine-roadmap.md`.
5. Run `cargo test -p xtask --locked`.
