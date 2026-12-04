# Phase 14 Validation Map

Run with `CARGO_TARGET_DIR=C:/development/gate-target`; never `cargo bench --benches`. Real packs live in `target/earth/*` (untracked); their tests skip with a message when absent.

| Requirement | Automated command | Manual check (flight) |
|---|---|---|
| DATA-01 deterministic bake | `cargo test --release -p planetary-bake --test bake`; `cargo test --release -p planetary-app --test dataset_goldens` | none |
| DATA-02 dataset arm through LOD path, both topologies | `cargo test --release -p planetary-app --test dataset_planet`; `cargo test --release -p planetary-dataset --test dataset_terrain` | orbit-to-surface descent looks continuous |
| DATA-03 colour and water classes | `cargo test --release -p planetary-dataset --test colour`; `cargo test --release -p planetary-bake --test water` | orbit recognisability sign-off; epoch and snow-from-photograph veto |
| DATA-04 tile cache telemetry, missing-tile fallback | `cargo test --release -p planetary-app --test dataset_streaming` | none |
| DATA-05 descent budget | plan 14-10 gate (not yet executed) | descent budget on the user's machine |
| DATA-06 licences, no dataset in git | `cargo test --release -p planetary-bake --test licences` | none |
| DATA-07 plausibility, goldens | `cargo test --release -p planetary-dataset --test hypsometric`; `cargo test --release -p planetary-app --test dataset_goldens` | none |
| DATA-08 relief and bathymetry scales, ice poles | plan 14-09 tests (not yet executed) | poles and shallow seas look right |
| DATA-09 ADR-0021 accepted | none (checklist in ADR-0021) | human flight, plan 14-14 |
