# ADR-0056: Runtime variables and console commands

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: VAR-01 to VAR-04 / v1.8 Phase 41 (backlog 999.31)
- Related: ADR-0008 (stable ordering), ADR-0018 (read-only overlay), ADR-0053, ADR-0055, `.planning/research/engine-architecture-review.md` section 5.1

## Context

Settings were typed RON config plus a large ad hoc CLI flag set; the F3 overlay is read-only (ADR-0018) and the F1 menu covers only the planetary app's runtime settings. Nothing let a module declare a tunable value with a range and documentation, or let a user change it live.

## Decision

1. **Registry in `engine-core`.** `Vars` holds `VarDef { name, doc, default, range }` and the current `VarValue` (`Bool`, `Int`, `Float`, `Text`), in a `BTreeMap` (stable listing and file order, no hashing of names). Names are lowercase ascii, digits, `_` and `.` separators.
2. **Strict sets.** A set parses text as the definition's kind or takes a typed value of the same kind; wrong kind, out of range and non-finite floats are errors that leave the value unchanged. No silent clamping.
3. **Observation.** `generation()` and `drain_changed()` (each changed name once, first-change order); setting the same value is not a change. No callbacks (single-threaded queue style as ADR-0052).
4. **Layers.** Defaults, then a per-user ron file (only non-default values, size cap `MAX_CONFIG_BYTES`), then the `ARC_VARS` string (`name=value;...`, applied by `Runtime::new`). Values for names not registered yet wait and are validated at `register`; failures go to `rejected()`, never fatal.
5. **Commands.** `Vars::execute(line)` implements `help`, `list [prefix]`, `get`, `set`, `reset` as pure text in and out, so a console widget, a script and a test share it.
6. **Overlay rule (ADR-0018).** The F3 overlay stays read-only. Editing is by commands, file and environment; `overlay_lines()` shows non-default values. A text entry widget is deferred until the platform delivers text input events; the F1 menu already shows that interactive widgets are possible when a consumer needs them.
7. **SDK.** `SceneState::vars`, `Runtime::scene_mut`, re-exports of `Vars`, `VarDef`, `VarValue`, `VarError`.

## Alternatives Considered

- Variables as a global static registry: hidden state and test interference; a field of `SceneState` is explicit.
- Derive-based or macro registration: nothing needs it yet; plain definitions are enough.
- Interned name hashes: names never reach a file as hashes, so the stable-hash promise does not apply; revisit if variables become per-frame hot reads.
- Converting the planetary flags now: each flag has its own parse rules and start-up-only semantics; do it per flag when a consumer needs live tuning.

## Consequences

- Reads are a map lookup by name; hot loops should cache the value, reacting to `drain_changed`.
- Persistence is the app's call (`user_layer_ron`); an unknown name in the user file is kept pending forever and is not reported until registration.
- Text values cannot contain `;` in `ARC_VARS`.

## Evidence

- `engine-core` `vars::tests` (registration rules, typed sets and rejections, change tracking, env layer with pending and rejected entries, user layer round trip and caps, console commands), `engine-sdk/tests/vars.rs` (registration in setup, a console edit visible next frame and reported once, env string before registration).

## Amendment (Phase 51 review)

Caps: names 128 bytes, text values 4096 bytes without control characters (`VarError::BadText`), console lines 1024 bytes, 256 kept rejections, 1024 overrides waiting for registration. A name that is valid but never registered stays pending and is not an error; `Vars::pending_names` lists them (usually typos). A NaN range bound rejects every value. A non-UTF-8 `ARC_VARS` is reported in `rejected()`. Integer ranges are compared as `f64`, so bounds beyond 2^53 are not exact. Entries are separated by `;`, not `,`.
