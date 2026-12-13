# Phase 60 verification

- SOL-01 pass (tests/solver.rs: stack sleeps, wake, no jitter).
- SOL-02 pass (restitution curve 1e-9, slope stick/slide, energy envelope).
- SOL-03 pass (golden, shuffle detected and documented).
- SOL-04 partial: PNG sequence and sheet done and viewed; `--live` deferred to Phase 62 (ADR-0074/0076).

Gates: clippy -D warnings, fmt, per-crate tests, check-deps.
