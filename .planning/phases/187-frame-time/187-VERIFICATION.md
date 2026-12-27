# Phase 187 verification

- `cached_cascades_do_not_all_redraw_in_the_same_frame`, `a_cached_cascade_is_kept_while_the_slice_fits_and_refitted_when_it_does_not` (engine-render).
- Benchmarks in `docs/benchmarks/village_tour_v140*.txt` and `village_tour_v139_same_session_*.txt`; `ARC_BENCH_CSV` histograms of the cascade row (redraws of 8 to 12 ms: 164 to 125 readings per run).
- replay_dump of `flight.path` (480x270, every frame): 3150 of 3150 files byte-identical, stashed tree against the final tree.
