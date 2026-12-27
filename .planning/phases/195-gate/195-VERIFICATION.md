# Phase 195 verification

- fmt, clippy --workspace --all-targets --locked -D warnings, `cargo xtask check-deps` (29 packages), `scripts/village-shards.sh check` (15 village tests, each in exactly one of 8 shards): pass.
- Full `cargo test --workspace --no-fail-fast --locked`: EXIT 0, 2302 passed, 0 failed, 40 ignored (hardware Arc B580 and WARP both present; `gpu_lab` ran its software and hardware tests, goldens included).
- Planets: `replay_dump` of `flight.path` (480x270, every frame), tracked changes stashed against the final tree: 3150 of 3150 files byte-identical (`diff -rq` empty). No planetary crate depends on `conventional-3d`.
- Village: no village or lit-shader code changed, so no bench was run; its GPU tests and shards pass and the texgen metal channel writes 0 as before.
- Follow-up after review (partial metals as a linear mix of two lobes): full workspace run was before it; after it ran fmt, clippy -D warnings, check-deps, conventional-3d lib and lab_matrix, gpu_lab with ARC_REQUIRE_ADAPTER=1 (16 passed; Arc max 1 level, 0 pixels over 2 on matrix and all; WARP bit-identical on the sheets; goldens unchanged), docs_policy, usage_doc, sdk_only, parity_table, banned_ops, village shards.
