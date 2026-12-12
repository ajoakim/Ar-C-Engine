# Phase 39: Panic hook, crash report and CPU memory accounting - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 39, REQUIREMENTS CRASH-01..03, backlog 999.32, `.planning/research/engine-architecture-review.md` section 5.2, ADR-0053, project-conventions.

<domain>
## Phase Boundary
`engine-diagnostics` (new `crash` and `memory` modules, a recent-log layer in `init`), `engine-assets` (one total accessor), `engine-sdk` (hook install in `run_app`, frame number, adapter, re-exports), `planetary-terrain` (one memory feed), a new tooling spike `spikes/alloc-bench`, docs and ADR-0054. The global allocator of the engine is NOT replaced.
</domain>

<decisions>
## Implementation Decisions
- **Hook.** `engine_diagnostics::install_crash_hook(CrashConfig)` chains the previous hook (default stderr output is kept, printed first), then writes `crash-<unix secs>-<pid>-<n>.txt` into a directory. Idempotent (a `OnceLock` on the config; a second call returns false). Re-entrancy is guarded per thread and every lock inside the hook is a `try_lock`, so a panic while the log ring is locked, or a panic in the report code, cannot hang or recurse. All file errors are ignored (a crash report must never turn into a second failure).
- **Content.** App name, app and engine version, thread, message, location, frame number and last frame dt, adapter summary, CPU memory counters, backtrace (only when `RUST_BACKTRACE`/`RUST_LIB_BACKTRACE` enables it; otherwise a line says how), last 64 log lines.
- **Recent logs.** `RecentLogLayer` (a `tracing_subscriber` layer) keeps the last 64 formatted events in a global ring, added to the `init` registry. It sees what the global filter lets through.
- **SDK.** `run_app` installs the hook (dir `crash-reports/`, or `ARC_CRASH_DIR`) unless `ARC_CRASH_REPORT=0`. `Runtime::frame_with` records the frame index and dt; `run_app` records the adapter summary. No `AppConfig` field (the planetary example builds it exhaustively).
- **Memory counters.** `engine_diagnostics::memory`: a global `BTreeMap<&'static str, u64>` behind a mutex with `set/add/sub/get/all`. Cheap enough (a handful of writes per frame, read by the overlay and the crash report). Fed by the streaming residency manager through `planetary-terrain` (`streaming.cpu`, from the new `ResidencyManager::cpu_used_total`). Jobs hold closures of unknown size, so no jobs counter (limitation). `DiagnosticsSnapshot::cpu_memory()` appends one gauge per counter; the planetary overlay snapshot uses it.
- **Written error policy.** Library crates return `thiserror` errors; panics are for bugs (broken invariants), never for I/O, bad input or exhausted budgets. Recorded in the ADR and `docs/sdk-usage.md`.
- **Allocation measurement.** The workspace forbids `unsafe`, so a counting `GlobalAlloc` lives in the tooling spike `spikes/alloc-bench` (own lints, opt-in, never linked into the engine). It runs a headless `Runtime` on `NullBackend` and records allocations and bytes per frame; the number goes into the ADR as the baseline before any arena.
- No new external dependencies (std `Backtrace`, `OnceLock`, `payload_as_str`).
</decisions>
