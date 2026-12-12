# ADR-0053: Input actions and axes

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: ACT-01 to ACT-03 / v1.7 Phase 38 (backlog 999.23, first slice)
- Related: ADR-0052 (events and stages), `.planning/research/engine-architecture-review.md` section 3.4

## Context

Controllers matched raw `KeyCode`s in private bitsets (`FreeFlight`, `FlyCamera`), so keys could not be rebound, loaded from a file or fed from a gamepad.

## Decision

1. **`ActionMap`** lives in `engine-sdk` (`actions` module). It consumes the engine-owned `InputEvent` (no winit) and gamepad values as the plain `PadEvent` (`Button`, `Axis`); there is no device backend, so an application or a later crate feeds `handle_pad`.
2. **Bindings.** `Binding::{Key, Mouse, Pad}`; a `Chord` is bindings that must all be down; `AxisSource::Keys { neg, pos }` or `AxisSource::Pad { axis, scale }`. An `ActionDef` has chords, axes and a `dead_zone`. Value = chord (1) plus axis sources, clamped to [-1, 1]; held means value != 0. The dead zone applies to gamepad axes: below it 0, above it rescaled so the output is continuous.
3. **Edges.** Evaluated at every event and latched; `end_frame` clears them. A press and release inside one frame still reports both edges. Key repeats never change state. Focus loss releases everything.
4. **Contexts** group actions and can be switched; an action resolves over all active contexts (chords ORed, axes summed).
5. **Rebinding and files.** `define`, `rebind` (chords), `set_axes`, `set_context`, `from_ron`, `to_ron`. Every entry point validates (empty names, empty chord, dead zone outside [0,1), non-finite scale, duplicate contexts, unknown ron fields) and returns `ActionError`; a failed rebind leaves the map unchanged. `KeyCode` and `MouseButton` gained serde derives (`serde` is already a workspace dependency; no new external crate).
6. **Flight.** `FreeFlight` (planetary) and `FlyCamera` (conventional) read `move_forward`, `move_right`, `move_up`, `roll`, `boost`, `toggle_mode` from a default map with the old keys. A scripted 3000-step trace is pinned bit for bit before and after (`scripted_trace_is_bit_stable`). One deliberate difference: two keys on one side (W and Up) no longer clear each other when one is released, because the old shared bit did.
7. **Events not used.** Actions are polled state with latched edges, not a stream; `EventQueue` would add nothing here.

## Consequences

- No input consumption or priority between contexts, and no rule that a longer chord suppresses a shorter one that shares a key (Ctrl+S also fires an `S` binding).
- Key identity is the physical `KeyCode` set the platform maps (a fixed subset plus `Other`); bindings to unmapped keys are not possible until that enum grows.
- Gamepad device support (hotplug, mapping databases, rumble) stays backlog; only the plain-value layer exists.
- Rebinding UI and per-device profiles are not included; save and load go through ron text the app stores.

## Amendment (Phase 51 review)

`ActionMap`'s `Deserialize` validates (dead zone, scales, empty chords, duplicate contexts) exactly as `from_ron` does, so a NaN dead zone cannot enter through another deserializer, and `from_ron` rejects text over 1 MiB. Action count per file is bounded only by that size.
