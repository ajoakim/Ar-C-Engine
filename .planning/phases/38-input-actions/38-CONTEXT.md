# Phase 38: Input actions - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 38, REQUIREMENTS ACT-01..03, backlog 999.23, `.planning/research/engine-architecture-review.md` section 3.4, ADR-0052, project-conventions.

<domain>
## Phase Boundary
`engine-platform` (serde derives on `KeyCode`, `MouseButton`), `engine-sdk` (new `actions` module), the two flight controllers (`FreeFlight` in planetary-app, `FlyCamera` in conventional-3d), docs and ADR-0053. No gamepad device backend (needs an external crate; stays backlog). `InputEvent` is not changed.
</domain>

<decisions>
## Implementation Decisions
- **Where.** `engine_sdk::actions`. It consumes `InputEvent` (already engine-owned, no winit). `engine-core` is untouched.
- **Bindings.** `Binding::{Key(KeyCode), Mouse(MouseButton), PadButton(PadButton)}` plain enums. A `Chord` is a list of bindings that must all be down. Axis sources: `AxisSource::Keys { neg, pos }` (two bindings, -1/+1), `AxisSource::Pad { axis: PadAxis, scale }`, so a gamepad stick is a plain value fed by `ActionMap::handle_pad`.
- **Actions.** `ActionDef { chords, axes, dead_zone }`. Value = clamp(1.0 if any chord down + sum of axis sources, -1, 1) with the dead zone applied to the analog part (below it 0, above it rescaled so the edge is continuous). `held` = value != 0. Pressed and released edges are latched at event time and cleared by `end_frame`, so a tap shorter than a frame is not lost.
- **Contexts.** Named sets of actions. `set_context(name, active)`; an action resolves over all active contexts (any chord down counts, axes sum). Unknown names give typed errors on mutation and `false`/0 on queries. No input consumption or priority (limitation, ADR).
- **Rebinding and ron.** `rebind(context, action, chords)`, `set_axes`, `from_ron`/`to_ron`, validation (empty chord, empty names, duplicate contexts, dead zone outside [0,1), non-finite scale) returns `ActionError`. Runtime state is `serde(skip)`.
- **Flight.** `FreeFlight` and `FlyCamera` use an action map with the default bindings reproducing today's keys; replay CSVs and free-flight tests must stay byte-identical. One intentional difference: two keys on one side (W and Up) no longer clear each other when one is released (the old bitset did).
- **Event queue.** Not used: actions are polled state, not a stream. Recorded in the ADR.
- No new external dependencies (`serde`, `ron` are already workspace dependencies); `Cargo.lock` is committed.
</decisions>
