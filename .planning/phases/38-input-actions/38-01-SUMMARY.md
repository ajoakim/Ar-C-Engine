---
phase: 38
plan: 01
requirements-completed: [ACT-01, ACT-02]
---
# 38-01 summary: ActionMap

**Built:** `engine-sdk/src/actions.rs` (`ActionMap`, `ActionDef`, `Binding`, `AxisSource`, `PadEvent`, `ActionError`), serde derives on `KeyCode` and `MouseButton`, 10 unit tests (edges, tap in one frame, chord, keys axis, dead zone below/at/above, pad values, contexts, focus loss, rebind, ron round trip and typed errors).

**Deviations:** key repeats are ignored inside the map so a repeat after focus loss cannot revive a key. No new external dependencies (`serde`, `ron` added to engine-sdk and `serde` to engine-platform from the workspace table; `Cargo.lock` committed).
