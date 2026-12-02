# Summary: engine architecture review and backlog

Delivered
- `.planning/research/engine-architecture-review.md`: top ten findings, then rendering, runtime foundation, assets and tooling, diagnostics and other subsystems, each with what exists (verified in code), what is missing, priority, size and home (core, extension, tool).
- `.planning/ROADMAP.md`: backlog entries 999.16 to 999.33 (18 items, grouped by theme) pointing at the review sections.
- `.planning/research/advanced-engine-roadmap.md` section 0: replaced "no render graph, no compute-pass abstraction" with the post-Phase-16 state (graph exists but only `main_p0` is declared and the real frame is hand-sequenced; compute capabilities, cull kernel, timestamps and post stack exist).

Claims corrected or confirmed during verification
- Confirmed: single-pass `main_p0`; no dt clamp, fixed-step or pause; `JobHandle::wait` blocks; no debug draw, runtime variables, panic hook or gamepad; hash grid update cost (ADR-0006); WGSL compiled in with `include_str!`; no asset dependency graph or reload.
- Softened: the `Module` lifecycle exists in engine-core, but whether every app runs through it was not traced, so it is listed as an open check.
- Note: asset classes with byte budgets already exist (`ClassBudget`), so the gap is stated as lifetime classes beyond budget classes.

No code changed.
