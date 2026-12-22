# Phase 164: LOD cost and the ridged peak

Goal: measure the CPU cost of the meadow's levels of detail and of the village build; if the grass alone passes 2 ms a frame, cache the selection (ADR-0145). Optional: a ridged snow peak.

## Measured (release, this machine)

- `LodBatch::select` over 25 000 tufts (`tests/lod_batch_bench.rs`): 1.4 ms with a new camera cell each frame, 0.55 ms walking after the cache. Under the 2 ms line for the grass alone.
- The whole village: 56 911 instances in 51 batches, 2.5 to 3.0 ms a frame before the change (a temporary timer in the frame update, removed).

## Decision

Cached per camera cell of 0.25 m anyway: the whole pass crosses 2 ms and the cache is 20 lines with a test. The peak is `t^1.9 * (0.7 + 0.3 * ridge * t)`.
