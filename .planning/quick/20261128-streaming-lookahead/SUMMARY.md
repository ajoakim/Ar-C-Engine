# Summary: streaming lookahead and capped uploads

Changed: `planetary-app` (new `lookahead.rs`, `lib.rs`, `stream_bench.rs`, example flags, README),
`planetary-terrain` (`system.rs`: predicted selection, low-priority requests, upload byte cap),
`engine-streaming` (`StreamManager::set_priority`), `docs/sdk-usage.md`. Not touched: terrain.rs,
LOD bounds proofs, goldens, the untracked data files.

## What it does
- Velocity lookahead: `MotionTracker` smooths velocity, acceleration and turn rate; the predicted
  pose is `H` seconds ahead (1.5 s at constant speed, x2 while accelerating, x0.5 while braking,
  capped at `--lookahead`, default 3 s; no reversal predicted; turn capped at 0.6 rad; altitude
  floored at 30% of the current one). `TerrainSystem::set_lookahead` runs a second
  `select_cells_with` (own hysteresis state, every 2nd frame) and requests the cells only that
  view needs at `Priority::Low`, only with capacity the current view left over (<= 4 per frame,
  <= 24 outstanding, only into free start slots). Promoted to normal priority when the current
  view needs them, cancelled 8 frames after the prediction dropped them (grace = no flapping).
  Predicted resident cells are touched first in the LRU (first eviction victims). Rendering is
  unchanged: only resident cells are drawn, coarse fallback stays.
- Upload byte cap: `TerrainConfig::upload_bytes_per_frame` (library default 0 = unlimited so every
  existing test is unchanged; the flight example defaults to 384 KiB, about six cells, `--upload-kb`).
  First upload per frame always admitted; once one is refused none later overtakes it (manager
  order is priority, then request order, so current-view cells go before predicted ones). Base
  levels (<= 3, the coverage fallback) are exempt: a first version without the exemption delayed the
  bootstrap (frames-to-detail 5 -> 25).
- Flags: `--lookahead <s>` (default 3 for flights, 0 = off; off for `--bench-descent` and
  `--headless`), `--upload-kb <kib>`. Library default for lookahead is off.

## Measurements (`flight.path`, hex, generator 3, release)
Paced headless `--replay-path flight.path --bench-stream --frame-ms 33` (null backend), A = both off,
B = new defaults:

| | A | B |
|---|---|---|
| frames with coarser-than-wanted cell at camera | 0.9% | 0.1% |
| frames where drawn != wanted anywhere | 30.6% | 6.1% |
| lag at camera max / frames-to-detail max | 1 / 5 | 1 / 5 |
| uploads (total) | 4564 | 5514 (+21%) |
| requests: current / predicted | 4690 / 0 | 757 / 4764 (31 promoted, 0 cancelled) |
| mean / p99 prepare+gpu cost (ms, telemetry) | 4.20 / 8.06 | 5.48 / 10.34 |
| frames after frame 30 with > 384 KiB uploaded | 95 (cap off) | 7 |

Real GPU (Intel Arc B580, Vulkan) windowed replay, `--perf-log`:

| | off | new |
|---|---|---|
| frames drawn_leaves < wanted_leaves | 30.2% | 6.8% |
| frame ms mean / p99 / max | 31.4 / 44.9 / 47.5 | 31.5 / 44.2 / 50.5 |
| gpu_frame ms mean / p99 | 2.30 / 5.54 | 2.76 / 5.46 |
| prepare ms mean / p99 | 1.88 / 3.60 | 2.74 / 5.90 |
| upload bytes/frame p99 / frames > 384 KiB after frame 30 | 466112 / 71 | 349584 / 6 |
| total uploads | 4560 | 5501 (+21%) |

Honest notes:
- The 51% quoted in the problem is `drawn_leaves < wanted_leaves` of the earlier `replay.csv`; on this
  build the same metric is 30% without the change, 6.8% with it. The lag AT the camera was already
  small (<= 1 level), so the visible gain is in the periphery, not at the nadir.
- Frame time did not improve: p99 44.9 -> 44.2 ms is noise, frames over 40 ms went 42 -> 50. The spikes
  are not upload bursts on this GPU (frame cost barely correlates with uploaded bytes); the byte
  cap only removes the rare >384 KiB frames. Prepare cost grows by about 0.9 ms (second selection).
- More generation is the price: +21% tiles generated and uploaded (predicted cells never reached).
- A 256 KiB cap without the base-level exemption made things worse (not converged 29% -> 39%,
  frames-to-detail 25); rejected.
- Frames where the base levels burst (descent through levels <= 3) still upload > 384 KiB by design.

## Tests
`planetary-terrain/tests/lookahead.rs` (prefetch hit, current-before-predicted queue order and caps,
same path twice identical, jittering prediction does not flap, stale cancel after grace, byte cap
spreads/admits first/converges), `planetary-app/tests/lookahead.rs` (deterministic descent, partition
kept, off by default), `lookahead.rs` unit tests (prediction math), `engine-streaming` `set_priority`.

## Gates
`cargo fmt --check` ok; `clippy -D warnings` planetary-core, planetary-app, planetary-terrain
(and engine-streaming) ok; `cargo test` for those four ok (68 test binaries); `cargo test -p xtask
--locked` ok (docs_policy sees the new flags); strict descent gate
`--bench-descent --frames 600 --generator 3 --budget-ms 8 --strict` PASS (worst band p95 3.92 ms);
`rm -rf target/criterion/mesh_build; cargo bench -p planetary-core --bench mesh;
bash scripts/mesh-ratio-check.sh 3 2 1.5` PASS (0.78..1.09).
