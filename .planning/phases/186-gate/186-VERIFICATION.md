# Phase 186 verification

- See `.planning/milestones/v1.39-MILESTONE-AUDIT.md`.
- Bench, same session, B580, 1080p, release, 3000-frame tour: v1.38 tree 69.9 and 68.5 fps; v1.39 69.2 and 65.5 fps.
- replay_dump `flight.path` (480x270, every frame): 3150 of 3150 files byte-identical, stashed tree against the final tree.
- fmt, clippy -D warnings --all-targets, check-deps, `village-shards.sh check` pass. Full workspace test: full `cargo test --workspace --no-fail-fast --locked` on the final tree EXIT 0, 2284 passed, 0 failed (the first run failed one test, `town_house_windows_are_recessed...`, which measured the glass against the unbulged wall plane; fixed in the test, then the whole suite re-run).
