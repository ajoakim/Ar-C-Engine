# Phase 41: Runtime variables and console commands - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 41, REQUIREMENTS VAR-01..04, backlog 999.31, `.planning/research/engine-architecture-review.md` section 5.1, ADR-0008, ADR-0018, ADR-0053 to ADR-0055, project-conventions.

<domain>
## Phase Boundary
`engine-core` (new `vars` module: `Vars`, `VarDef`, `VarValue`, `VarError`), `engine-sdk` (`SceneState.vars`, `ARC_VARS` applied in `Runtime::new`, re-exports), docs and ADR-0056. No console widget with text entry (the platform has no text input events), no conversion of the planetary CLI flags (that needs a consumer pass per flag), no new dependency.
</domain>

<decisions>
## Implementation Decisions
- **Values.** `VarValue` is `Bool`, `Int(i64)`, `Float(f64)` or `Text(String)`. A definition fixes the kind; a set must parse as that kind (`true/false/1/0/on/off` for bool). Numeric definitions carry an optional inclusive range. Out-of-range, non-finite and wrong-kind sets are errors and leave the value unchanged (no silent clamp).
- **Names.** Lowercase ascii, digits, `_` and `.` separators, non-empty, no leading or trailing dot. Stored in a `BTreeMap` so every listing and file is in a stable order (ADR-0008); no hashing of names.
- **Change observation.** `generation()` counts successful changes; `drain_changed()` returns the names changed since the last drain, once each, in order of first change. A set to the same value is not a change.
- **Layers.** defaults, then a per-user ron file (`BTreeMap<String, VarValue>`, only non-default values, size cap `MAX_CONFIG_BYTES`), then an `ARC_VARS` override (`name=value;name=value`). A value for a name that is not registered yet waits in a pending map (text for the env layer, typed for the file layer) and is validated at `register`; failures go to `rejected()` as `(name, message)` and are never fatal. Later layers win over earlier pending values.
- **Console.** `Vars::execute(line) -> Vec<String>` with `help`, `list [prefix]`, `get name`, `set name value`, `reset name`; errors are lines starting with `error:`. Pure text in and out so a future console widget and a test harness use the same code.
- **SDK.** `SceneState.vars: Vars`; `Runtime::new` applies `ARC_VARS` once; `Vars::overlay_lines()` returns `name = value` for non-default variables so an app can `.note` them (read-only rule of ADR-0018 stays; ADR-0056 records that editing goes through commands, file and environment).
- **Env switch.** `ARC_VARS` (name documented in `docs/sdk-usage.md`).
</decisions>

<canonical_refs>
- `.planning/research/engine-architecture-review.md` section 5.1
- `docs/architecture/adr/0018-debug-overlay-placement-and-font-licences.md`, `0055-in-process-span-ring-and-profiler-panel.md` (format)
- `crates/engine-core/src/config.rs` (size cap, ron error style)
</canonical_refs>
