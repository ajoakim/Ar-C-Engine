# Phase 71 context

Goal: a sandboxed, budgeted, deterministic script layer (ADR-0087) as its own extension family. Requirements SCR-01..05. Decisions: Rhai in a raw engine, no libm maths, per-call operation budget counted in `on_progress`, host trait with commit and rollback, hot reload by polling, `this` state.
