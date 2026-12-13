# ADR-0087: A sandboxed, budgeted, deterministic script layer (Rhai)

Status: accepted (Phase 71, SCR-01..05)

## Context

The engine should be driven by data files that can be edited while it runs: game rules, scenes, spawn sequences. CLAUDE.md fixes Rust as the only implementation language, so a C dependency (Lua through `mlua`) needs a justification that does not exist while a pure Rust interpreter does the job. The script layer must not weaken the engine's determinism (replays are bit for bit), must not read a wall clock (`Instant` lives in telemetry only) and must not become an assumption of the core.

## Decision

- Language: Rhai 1.27, pure Rust, in a new extension family `extensions/scripting/script-core` that depends on `rhai` and `thiserror` and nothing of the workspace. Features: `std`, `no_time` (no `timestamp`), `no_module` (no `import`); never `unchecked` (it removes the limits) and not the default `ahash/runtime-rng` (hash seeds are fixed at build time; no script-visible behaviour depends on hash order, object maps are `BTreeMap`). A test pins this.
- Sandbox: a raw engine with the core, logic, array, map and string packages only; `eval` is a disabled symbol; `print` and `debug` are captured into a bounded log; the only way out is a closed list of host functions registered by the application (`HostFn { name, arity }`). Rhai has no file, network, process or random function to remove.
- Deterministic maths: Rhai's maths package is not loaded because trigonometry, `exp`, `ln`, `log` and `**` call the C library and differ by platform. A script gets `+ - * /`, `%`, comparisons, integer maths with overflow checks (an error), `abs`, `min`, `max` and the exact `sqrt`, `floor`, `ceiling`, `round`, `int`, `to_int`, `to_float`. A golden hash of a script that uses only those is pinned for every platform; a repeat in one process alone could not show per-process variation.
- Budget: every call of a script function gets `Limits::max_operations` interpreter operations (default 200 000), counted in `on_progress`, plus limits on string, array and map size, expression depth and call depth. There is no clock, so the budget is the same on a slow and a fast machine. Rhai's own limit is not used because it reports no position; the progress callback ends the call with a marker that maps to `ScriptError::Budget`.
- Errors: `ScriptError::{Parse, Runtime, Budget, Limit, Host, MissingFunction, Value, Io}`, each with the file name and the line. Rhai gives no position to a budget or limit stop that happens inside a function (it replaces the position of a system error by the call site, which is none for the entry function), so those errors name the called function and the line it is defined on.
- Transactions: the host trait has `call`, `commit` and `rollback`. Host functions that change the application buffer the change; `commit` applies it after the script call returned `Ok`, `rollback` drops it on any error or budget stop, and the script's own state (`this`) is restored. An aborted tick leaves nothing half applied. Reads see the state as it was when the call began.
- State: script functions keep state in `this` (a map the script object owns, bound to every call); a hot reload carries it over.
- Hot reload: `ScriptWatcher` polls the file's modified time and size every N calls (frames, never seconds), compares the text, recompiles on a change and swaps; a broken edit is reported once with its line and the previous script keeps running (the shader reload pattern of ADR-0057).

## Alternatives Considered

- Lua through `mlua`: faster and widely known, but a C dependency against "Rust only", and its numbers are `f64` through libm as well.
- Rhai with its standard package: simpler, but trigonometry would make a script's results platform dependent.
- `rune`, `piccolo`: younger, less documentation, no clear gain.
- Rhai's own `max_operations`: no line in the error.
- Wasm modules: a second toolchain for script authors; heavier than the use needs.

## Consequences

- Scripts are slower than Rust (an interpreter); gameplay rules and spawn logic fit, the solver stays in Rust.
- Rhai is not hardened against hostile input: budgets and a closed host surface stop mistakes and runaway loops, not an attacker (stated in the docs).
- `cargo deny` needed two scoped exceptions: `smartstring` (MPL-2.0, file-level copyleft, used unmodified) and `tiny-keccak` (CC0-1.0, public domain) from rhai's dependency tree.
- Functions cannot see script globals; state goes through `this` and nested helpers are called as methods (`this.helper(x)`).

## Evidence

`extensions/scripting/script-core/tests/script.rs`: infinite loop stopped with a typed error and nothing half applied, size and depth limits, sandbox refusals (eval, import, timestamp, trigonometry, `**`, file access, random), file and line in every error, `this` state restored after a failed call, golden hash `0x9245793b8e0c7d05`, budget counted as work, values both ways, captured print, hot reload (swap, failure, state carried, fix). `tests/deps_only.rs` pins dependencies and features.
