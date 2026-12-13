# Phase 59 verification

| Requirement | Status | Evidence |
|---|---|---|
| COL-01 | complete | `tests/broadphase.rs` (equal to brute force, sorted, no static-static), `tests/broadphase_bench.rs` numbers in ADR-0075 |
| COL-02 | complete | `tests/collision.rs` (five pair types, unit normals, swap symmetry, zero depth at touching, separation) |
| COL-03 | complete | `tests/queries.rs` (ray against marching brute force, overlap, nearest hit); first slice of backlog 999.24 |
| COL-04 | complete | `tests/toi.rs` (`a_ball_at_50_m_per_s_does_not_pass_a_thin_cushion`, closed forms, random sweeps) |

Gate (exit 0): `cargo fmt --all -- --check`; `cargo clippy -p physics-core -p physics-demo -p xtask --all-targets --locked -- -D warnings`; `cargo test -p physics-core -p physics-demo -p xtask --locked`; `cargo xtask check-deps`.

Limits: the tests use a seeded generator instead of proptest (not a workspace dependency; no shrinking); bench numbers are one machine; box time of impact and rotation sweeps are out of scope; Linux and macOS for CI.
