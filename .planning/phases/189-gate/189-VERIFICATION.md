# Phase 189 verification

- replay_dump `flight.path` (480x270, every frame): 3150 of 3150 files byte-identical.
- fmt, clippy `-D warnings --all-targets`, `cargo xtask check-deps`, `scripts/village-shards.sh check` (15 tests in exactly one shard): pass. Full `cargo test --workspace --no-fail-fast --locked`: EXIT 0, 2286 passed, 0 failed.
