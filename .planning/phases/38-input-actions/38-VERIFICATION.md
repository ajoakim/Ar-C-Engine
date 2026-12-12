# Phase 38 verification

| Requirement | Status | Evidence |
|---|---|---|
| ACT-01 | complete | `engine-sdk` `actions::tests` (edges, chord, contexts, keys and pad axes); `ActionMap` consumes `InputEvent` and plain `PadEvent`, no winit in the SDK API |
| ACT-02 | complete | `actions::tests` dead zone, rebind (and unchanged-on-error), ron round trip, typed `ActionError` for malformed, unknown-field, bad dead zone, empty chord, duplicate context |
| ACT-03 | complete | `FreeFlight` and `FlyCamera` on default maps; `tests/free_flight.rs::scripted_trace_is_bit_stable` identical before and after; rebound-key tests in both; gamepad values via `handle_pad` (tests) |

Gate (all exit 0): `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask check-deps`, `cargo test -p engine-sdk -p engine-platform -p conventional-3d`, `planetary-app` `free_flight` (lib and tests), `free_flight_app`, `sdk_only` of planetary-app and conventional-3d, `xtask` `docs_policy`. The slow planetary debug suites were not run.

Limits: no gamepad device backend; no input consumption or context priority; longer chords do not suppress shorter ones; only mapped `KeyCode`s are bindable; two same-direction keys no longer clear each other on release.
