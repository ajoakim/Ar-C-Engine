# Phase 62 verification

- POL-01 pass: `tests/pool.rs` (table validates and round-trips, bad input rejected, six cushions at nose height, rack geometry and stability, every pocket takes a ball aimed at it, the pocketed ball is below the bed).
- POL-02 pass: strike closed forms (centre, follow, draw, side spin, elevation), rejected strikes, a RON shot list drives the break (a ball is pocketed in the break with seed 7) and the pocket scene.
- POL-03 pass: materials differ in the table (ordering asserted), cloth, cushion rubber, wood rails and phenolic balls look different in the pictures read by the executor; stun/follow/draw behave as the closed forms say.
- POL-04 pass: PNG sequences and contact sheets for `break`, `spin`, `pocket` (read and iterated), `pool_demo --live` and `physics_frames --live` open a window (started, adapter Intel Arc, ran until killed); the headless window test renders the break on the software adapter and the picture changes after Space. Flags in `docs/sdk-usage.md`.
- SOL-04 pass: `physics_frames --live`.

Gates: clippy -D warnings, fmt, per-crate tests, check-deps (run at the end of Phase 63).
