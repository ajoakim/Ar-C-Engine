---
phase: 20-desert-archetype
plan: 05
status: complete
requirements: [ARCH-02, ARCH-04]
---
# 20-05 Summary: gate and bookkeeping

| Gate command | Result |
|--------------|--------|
| `cargo test -p planetary-core -p planetary-terrain -p planetary-app` | pass (82 test binaries ok, exit 0) |
| `ARC_REQUIRE_GOLDENS=1 cargo test --release -p planetary-app --test rocky_golden` | pass (CPU hash and image diff unchanged, goldens never regenerated after 20-01) |
| `cargo clippy ... --all-targets -D warnings` (core, terrain, app) | clean |
| `cargo fmt --check` | clean for all Phase 20 files; the only diff is the pre-existing `tests/sdk_only.rs`, untouched |
| `cargo run -p xtask -- check-deps` | OK (22 packages) |
| `planetary_flight --planet-seed 1 --archetype desert --headless 30` / `rocky-airless` | exit 0 both; `--archetype ice` exits 1 with "implemented: rocky-airless, desert" |
| `git diff 9b5c7f9 -- crates` | empty (engine core untouched) |

Docs: `docs/planetary-catalog.md` desert marked implemented with the shipped parameters; ARCH-02 complete in REQUIREMENTS; ROADMAP and STATE updated. No new text names the reference game.
