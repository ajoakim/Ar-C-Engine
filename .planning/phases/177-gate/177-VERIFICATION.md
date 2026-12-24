# Phase 177 verification

- Benchmark: GPU 59.9 to 21.3 ms avg, 15.7 to 38.7 fps sustained (not 60).
- replay_dump `flight.path`: 1051 of 1051 PNGs byte-identical.
- fmt, clippy -D warnings --all-targets, check-deps, `village-shards.sh check` pass.
- Full `cargo test --workspace --no-fail-fast` on the final tree: 2259 passed, 1 failed (my `repeated_gpu_readback_is_one_sample` expected one row, the snapshot also has `total`); test fixed, `cargo test -p engine-sdk` then 0 failed, fmt and clippy clean. The full workspace was not re-run after that one-line test fix (about 2 hours).
