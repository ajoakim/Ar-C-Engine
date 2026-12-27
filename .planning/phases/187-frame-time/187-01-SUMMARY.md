# Plan 187-01 summary

Done. Bake 56 to 62 ms (start-up 21 s total). 720p tour: 80.8 to 84.4 fps, frames over 16.7 ms 60 to 34 of 3000, maximum 39.8 to 26.6 ms. 1080p: GPU-bound at 57.5 and 59.0 fps against 54.7 and 58.6 to 58.9 for the v1.39 tree (run-to-run spread about 4 fps), over-budget frames 232 to 252 against 187 to 341: not a measurable change at 1080p. `cpu instances` 3.5 to 2.8 ms. Windowed (default size, still camera): average 12.7 to 10.1 ms, p95 17.1 to 13.4 ms. Remaining: far-cascade instance casters, the first presented frame (155 to 190 ms), 21 s start-up.
