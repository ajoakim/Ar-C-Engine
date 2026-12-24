# Phase 180 verification

- See `.planning/milestones/v1.37-MILESTONE-AUDIT.md`.
- Benchmarks: 37.7 to 65.2 fps sustained (3000 frames, B580, 1080p, release).
- replay_dump `flight.path`: 3150 of 3150 files byte-identical.
- fmt, clippy -D warnings --all-targets, check-deps, `village-shards.sh check` pass.
- Full `cargo test --workspace --no-fail-fast --locked` on the final tree: EXIT 0, 2270 passed, 0 failed.
