# Phase 208 verification

- `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo xtask check-deps`: OK (29 packages).
- `cargo test -p planetary-core --locked --no-fail-fast`: 384 passed, 0 failed, 1 ignored.
- `cargo test -p planetary-app --test sdk_only --locked`: 8 passed. It first failed on a `use BodyKind::` line in
  `system.rs`; after that one-line fix, sdk_only, the system and banned_ops tests and clippy were rerun (the full
  planetary-core run was not).
- `cargo test -p planetary-core --test system --release`: 7 passed, same bit goldens as the dev build.
- rustfmt: `cargo fmt -p planetary-core --check` clean. `cargo fmt --all --check` does not run in this worktree
  (Windows error 206, command line too long).
- Existing planet paths: unchanged by construction (no existing code edited); `replay_dump` was not re-run.
- Not run: tests of other crates, Linux.
