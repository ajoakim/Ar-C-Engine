# Phase 174 verification

- fmt, clippy -D warnings, `cargo xtask check-deps` pass; `village-shards.sh check`: 13 tests in exactly one of 8 shards.
- Full `cargo test --workspace --no-fail-fast`: see the end of this file.
- Full `cargo test --workspace --no-fail-fast` on the final tree: 318 test results, 0 failed, EXIT 0 (an earlier run hit a full disk, not a test failure, and was repeated after freeing space).
