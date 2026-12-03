# 11-09 summary: Linux terrain_relief golden via CI

## Outcome

- Local pre-push gate: fmt, clippy -D warnings, workspace tests, check-deps (plus four negative fixtures), check-canary (plus negative fixture), debug-overlay clippy and cargo deny were green locally. The first workspace run failed two `planetary-dataset` `sparse` tests; cause was a test bug (both tests shared one pid-keyed temp dir and deleted each other's files when run in parallel). Fixed in 6258818 with a per-call counter; 6 repeat runs green.
- PUSH 1 (user authorised): `git push origin master`, `629fb76..6258818`. The push-triggered CI run (47038582966) was cancelled, superseded by the dispatch run.
- Dispatch run id 47038581849 (`update_goldens=true`, master, head 6258818): all jobs green except `cargo-deny`.
- Linux golden taken from artifact `goldens-ubuntu-latest` (fresh directory outside the repo, only the one PNG copied, nothing executed): committed locally as 9c3e282.
- Other goldens in both artifacts compared with `cmp`: all identical to the repo copies. CI Windows `terrain_relief_v3.png` is byte-identical to the local WARP golden.
- Cross-platform determinism (ADR-0008 decision 9): the `build` jobs on ubuntu, windows and macos all passed, so GOLDEN_HEIGHTS_V3 and the v3 mesh goldens match on all three.

## Open items

- PUSH 2 (Linux golden commit + the commits after 6258818) is pending explicit user authorisation. Until it is pushed, origin CI is red on Linux for the missing golden (ARC_REQUIRE_GOLDENS=1).
- `cargo-deny` fails on CI only: `sha2 0.11.2` (via `planetary-bake`) is now a yanked version in the live index; not caused by Phase 11. Owner: Phase 13 (CI debt closure).
- Plan 10 must record: CI result of the push-triggered run after PUSH 2.
