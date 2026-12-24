# Phase 183 verification

- See `.planning/milestones/v1.38-MILESTONE-AUDIT.md`.
- Bench, same session, B580, 1080p, release, 3000-frame tour: v1.37 tree 65.3 and 64.8 fps; v1.38 61.8, 60.6, 60.2, 58.3 fps (`docs/benchmarks/village_tour_v138.txt` is the 61.8 run).
- replay_dump `flight.path` (480x270, every frame): 3150 of 3150 files byte-identical, stashed tree against the final tree.
- `ao_gpu` (hardware and software adapter), village-demo tests (14 gpu_village on the B580), `kit::` unit tests pass; fmt, clippy, check-deps, shard check, full workspace test: full `cargo test --workspace --no-fail-fast --locked` on the final tree EXIT 0, 2272 passed, 0 failed.
