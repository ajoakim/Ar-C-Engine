# ADR-0032: CI policy, macOS image goldens skipped and bench job non-blocking

- Status: accepted
- Date: 2026-12-03
- Requirement/Phase: DEBT-09, DEBT-10 / Phase 13
- Related: ADR-0005 (amendment on image-diff adapters)

## Context

Two CI questions stayed open after Phase 12: do macOS image-diff goldens exist and pass, and is the `bench (non-blocking)` job a gate. Evidence was read with `gh run list` and `gh run view --json jobs` (read-only; nothing triggered, nothing pushed):

| run id | event | run conclusion | `image-diff (macos-latest)` | `Verify image diffs` step (macOS) | `bench (non-blocking)` | `Criterion benches (quick)` step |
|---|---|---|---|---|---|---|
| 46102820541 (2026-11-28) | push | success | success | success | success | success |
| 46824334313 (2026-12-02) | push | failure (cargo-deny, build jobs) | success | success | success | success |
| 47038581849 (2026-12-03) | workflow_dispatch | failure (cargo-deny) | success | skipped (the `update_goldens` input was set, so the step's `if` is false) | success | success |

Facts:

- Only `golden/linux` and `golden/windows` exist under `crates/engine-render-wgpu/tests/` and `extensions/planetary/planetary-app/tests/`. There is no `golden/macos`.
- In `image_diff.rs`, with `ARC_REQUIRE_ADAPTER` and `ARC_REQUIRE_GOLDENS` empty (the macOS matrix row), a missing adapter or a missing golden prints `SKIP ...` and the test passes. So the macOS job is green without comparing any image.
- The bench job has `continue-on-error: true`, ran a quick criterion pass and uploaded `target/criterion`; it was green in all three runs. It never compares against a baseline.
- CI is called a few times per day, many runs are cancelled by concurrency (for example 46812344444, 46801482781, 46309523353), and the API returned no usable per-job or per-step timestamps (every job in a run reports the same start and end), so no per-job duration or bench variance could be derived from the runs. Step logs were not retrievable through `gh run view --log` at the time of writing. Only conclusions are cited.

## Decision

1. DEBT-09, macOS goldens: skipped, documented. macOS image goldens are not produced.
   - Reason: there is no software Metal adapter, hosted-runner Metal output differs from lavapipe (Linux) and WARP (Windows), and no stable golden is committed under `golden/macos`. Generating one needs a manual `update_goldens` workflow_dispatch run and a commit of the artefacts; no evidence shows that output is stable.
   - CI behaviour: the `image-diff (macos-latest)` job still runs. `require_adapter` and `require_goldens` are empty, so image tests print a skip message and pass. Green on macOS means "did not compare images", not "images match". CPU goldens (heights, hex, cube select) are not affected and do run on macOS.
   - Revisit: a hosted macOS runner exposes a deterministic software or Metal path whose output is identical across two consecutive runs, or the project ships on macOS and needs it. Then generate with the `update_goldens` input, commit `golden/macos`, and set `require_adapter` and `require_goldens` to "1" on that matrix row.

2. DEBT-10, bench job: stays intentionally non-blocking (`continue-on-error: true`); no threshold is active.
   - Reason: hosted `ubuntu-latest` runners are shared and noisy, benches run in `--quick` mode, and there is no stored baseline to compare against. The three cited runs only show the job runs and uploads output; they give no variance data, so a threshold would be a guess and would flake.
   - CI behaviour: records criterion artefacts only and never compares or fails on timing. A bench compile or run failure marks the job red-annotated but does not fail the workflow.
   - Revisit: store a baseline and collect enough recorded runs (at least 10) to show run-to-run variance under a stated percentage; then make the job blocking with that threshold. 20 percent is the starting proposal for that review only, it is not a gate today.

## Alternatives Considered

- Generate macOS goldens now: needs a manual run, and Metal output stability is unproven; rejected.
- Remove the macOS image-diff job: loses the build and CPU-golden signal that the row's neighbours give and hides the gap instead of stating it; rejected.
- Blocking bench with a guessed threshold: flaky on shared runners; rejected.
- Delete the bench job: loses the recorded artefacts; rejected.

## Consequences

macOS rendering regressions are not caught by image diffs; they rest on the Windows-first local verification and a human look. Performance regressions are not caught by CI; they rest on the local release benches and the strict descent bench. Both gaps are listed in `docs/limitations.md` and the premises in `docs/assumptions.md`.
