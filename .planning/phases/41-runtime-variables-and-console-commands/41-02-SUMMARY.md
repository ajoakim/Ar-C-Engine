---
phase: 41
plan: 02
requirements-completed: [VAR-04]
---
# 41-02 summary: SDK wiring and docs

**Built:** `SceneState::vars`, `Runtime::scene_mut`, `ARC_VARS` applied in `Runtime::new`, SDK re-exports, ADR-0056, sdk-usage section, limitations entry, ADR index row.

**Evidence:** `engine-sdk/tests/vars.rs` (2 tests), docs_policy.

**Deviations:** no console widget (no text input events); the planetary flags are not converted (recorded in ADR-0056 and limitations).
