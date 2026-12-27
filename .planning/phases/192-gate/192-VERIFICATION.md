# Phase 192 verification

- replay_dump flight.path (480x270, every frame): 3150 of 3150 files byte-identical, stashed tree against the final tree (diff -rq empty).
- fmt, clippy -D warnings --all-targets --locked, cargo xtask check-deps, scripts/village-shards.sh check: pass. Full cargo test --workspace --no-fail-fast --locked: EXIT 0, 2293 passed, 0 failed. (Clippy first caught too_many_arguments on draw_casters and three needless borrows in world.rs; fixed.)
