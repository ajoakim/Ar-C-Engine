# Contributing

## Ground rules

- Keep the core general. Planetary code only in `extensions/planetary`; physics only in `extensions/physics`; nothing under `crates/` may depend on `extensions/`. Run `cargo xtask check-deps` and `cargo xtask check-canary`.
- Prefer simple, measurable implementations; no abstraction without a current use. Record decisions as an ADR from `docs/architecture/adr/0000-template.md` (Status, Context, Decision, Alternatives Considered, Consequences, Evidence).
- Rust only. Toolchain is pinned in `rust-toolchain.toml`; edition 2024.
- Generation and streaming are asynchronous; rendering never blocks on them.

## Before a commit

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test -p xtask --locked --test docs_policy
```

## Conventions learned from CI

- Many files use CRLF; preserve line endings in scripted edits.
- `std::time::Instant` only in `planetary-app/src/telemetry.rs` or files named `*_bench.rs`.
- New dev-dependencies of planetary crates go in the pinned list in `planetary-app/tests/sdk_only.rs`; commit `Cargo.lock` when dependencies change (CI uses `--locked`).
- `docs/sdk-usage.md` must name every flag and environment variable of the planetary example (docs policy test).
- CPU twins of GPU kernels avoid banned float ops (`powi`, `log2`).
- No workarounds for GPU or software-adapter problems: find the root cause. Do not loosen a tolerance or skip a test to get green.
- A push cancels the in-progress CI run; wait for it to finish.
- Regenerate goldens only when a picture is meant to change, and look at the contact sheet first.

## Planning

Work is organised in phases and milestones under `.planning/` (requirements, roadmap, phase plans, audits).

## Editing this wiki

The wiki is generated from `docs/wiki/` in the main repository. Edit the files there (images go in `docs/wiki/images/` and are referenced as `images/<name>`), then publish:

```sh
scripts/sync-wiki.sh --dry-run   # show what would change
scripts/sync-wiki.sh             # clone the wiki repo, copy, commit, push
```

GitHub only creates the wiki repository after the first page is made in the web UI (Settings, Features, Wikis, then create a first page).
