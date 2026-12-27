# Plan 190-01 summary

- Lap timers found the 21 s: the layout (`buildings`, `streets`, `footpaths`) regenerated for every meadow-mask query (now built once), per-texel `powf` in single-threaded mip chains (lookups, three threads), wall bakes and photograph decode serial (threaded, same bytes). `village --bench` setup 20.6 to 23.4 s (v1.40 binary, same session) against 7.5 to 8.1 s.
- `App::warm_up_frames` (village: 3). Windowed first frames after it: 97.5, 69.9, 11.1, 10.1, 45.9, 10.1, 9.7, 13.7 ms (v1.40 doc: 155 to 190 ms for the first). Two frames near 70 to 100 ms remain.
- Tests: `the_lookups_equal_the_formulas`, `the_layout_is_built_once_and_shared`; texgen determinism tests pass.
