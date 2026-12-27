# Plan 192-01 summary

- Bench 1080p (3 runs each, alternating): v1.40 binary 60.7, 60.9, 58.2 fps; this tree 63.3, 58.4, 62.4 (one 400 ms frame in run 2). 720p (2 runs each): 84.9, 85.6 against 84.8, 84.3. Reports in docs/benchmarks (`village_tour_v140_same_session_*`, `village_tour_v141_*`).
- Planets: `replay_dump` of `flight.path` (480x270, every frame) 3150 of 3150 byte-identical, stashed tree against the final tree.
- Gates: see 192-VERIFICATION.md.
