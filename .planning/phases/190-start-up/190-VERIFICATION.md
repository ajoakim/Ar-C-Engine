# Phase 190 verification

- Bench setup phases before and after, 5 runs each (docs/benchmarks/village_tour_v140_same_session_*, village_tour_v141_*): 20.6 to 23.4 s against 7.3 to 8.1 s.
- Mip chains and bakes byte-identical (lookup test; `par_rows` is row-index deterministic). Village GPU pictures unchanged (village test suite).
- Warm-up measured with `village --live --profile` (`first frames (ms)` line).
