# Quick: streaming lookahead and capped uploads

Problem: while flying, detail visibly pops in and coarse cells are drawn on about half of the
recorded-replay frames (51% of frames of `flight.path` draw fewer leaves than wanted); a burst of
finished tiles uploaded in one frame can also spike the main thread. Streaming throughput is fine
in the paced headless harness (lag at the camera <= 1 level, throughput ratio about 1.1), so the
fix is predictive: start the work earlier and spread the uploads, not faster generation.

Design
1. `planetary-app/src/lookahead.rs`: `MotionTracker` (smoothed velocity, acceleration, turn rate;
   pure function of the `(dt, pose)` sequence) and `predict`: pose `H` seconds ahead, `H` from
   speed and acceleration along the velocity (1.5 s at constant speed, 0.5x..2x, capped by
   `--lookahead`, default 3 s), acceleration limited so a reversal is never predicted, turn
   capped, predicted altitude floored at 30% of the current altitude.
2. `planetary-terrain` `TerrainSystem::set_lookahead(Option<View>)`: second `select_cells_with`
   for the predicted view with its own hysteresis state (`pred_split`), every `predict_stride`
   frames; cells only it needs are requested at `Priority::Low` with the capacity the current view
   left unused (<= `predict_max_requests` per frame, <= `predict_max_pending` outstanding, only
   into free start slots). A predicted request the current view starts to need is raised to its
   normal priority (`StreamManager::set_priority`); one the prediction dropped is cancelled after
   `predict_grace_frames`. Predicted resident cells are kept fresh in the residency LRU before the
   current closure so they are the first eviction victims. Drawing is untouched: only resident
   cells are drawn, coarse fallback stays.
3. Upload byte cap: `TerrainConfig::upload_bytes_per_frame` (0 = unlimited in the library; flights use 384 KiB; base-level cells are exempt) in the
   `Budgeted` uploader wrapper: the first upload of a frame is always admitted, the rest wait for
   the next frame in the manager's order (priority, then request order), and once one is refused
   no later (smaller) one overtakes it.
4. Flags `--lookahead <seconds>` and `--upload-kb <kib>` in `planetary_flight` (docs/sdk-usage.md,
   README); `--bench-stream --out` gains `uploaded_bytes`, `pred_*` and `upload_deferred` columns
   and the report line "coarser-than-wanted at the camera / drawn != wanted / upload bytes".

Tests: prediction math, determinism (same path twice), priority ordering (current before
predicted, per-frame and capped), upload byte cap (spread, first always admitted, converges),
no flapping under a jittering prediction, stale cancellation after grace, `set_priority`.

Gates: fmt; clippy -D warnings on planetary-core, planetary-app, planetary-terrain; cargo test for
those; `cargo test -p xtask --locked`; strict descent gate and `scripts/mesh-ratio-check.sh 3 2 1.5`.
Out of scope: terrain.rs, LOD bounds proofs, v1/v2 behaviour and goldens.
