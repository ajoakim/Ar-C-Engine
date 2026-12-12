# ADR-0054: Crash report, CPU memory counters and error policy

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: CRASH-01 to CRASH-03 / v1.7 Phase 39 (backlog 999.32)
- Related: ADR-0051 (jobs), `.planning/research/engine-architecture-review.md` section 5.2

## Context

A panic in a windowed app left a console line and nothing else: no frame number, no adapter, no recent log, and the numbers a bug report needs were lost when the window closed. CPU memory was only visible per residency manager, and nothing measured what a frame allocates.

## Decision

1. **Panic hook** (`engine_diagnostics::install_crash_hook`). It chains the previous hook first, so the default stderr message is unchanged, then writes `crash-<unix secs>-<pid>-<n>.txt`. The report has app name and version, engine version, thread, message, location, frame number and last frame dt, adapter summary, CPU memory counters, a backtrace when `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` asks for one (otherwise one line says how), and the last 64 log lines. Installing is idempotent (the first configuration wins, later calls return false). Every lock in the hook is a `try_lock`, a per-thread flag stops re-entry, and file errors are ignored: a report cannot hang, recurse or become a second failure.
2. **Recent log ring** (`RecentLogLayer`, added by `init`): the last 64 formatted events, 512 characters each, behind a mutex. It sees what the global filter passes.
3. **SDK.** `run_app` installs the hook unless `ARC_CRASH_REPORT=0` (directory `ARC_CRASH_DIR`, default `crash-reports/`). `Runtime::frame_with` stores the frame index and dt (two relaxed atomics), `run_app` stores the adapter summary. Headless hosts call `install_crash_hook` themselves.
4. **CPU memory counters** (`engine_diagnostics::memory`): named `u64` byte counters (`set`, `add`, `sub`, `get`, `all`) fed by subsystems from numbers they already keep. Wired: `streaming.cpu` from the residency manager (`ResidencyManager::cpu_used_total`), set once per terrain update. `DiagnosticsSnapshot::cpu_memory()` turns them into overlay gauges (MiB) and the crash report lists them. The global allocator is not replaced or wrapped.
5. **Written error policy.** Library crates return `thiserror` error enums for everything that can happen at run time: bad input, missing files, exhausted budgets, device loss. `panic!`, `unwrap` and `expect` mark a broken invariant, a bug, and are fine there and in tests. `anyhow` only in binaries. Applications and examples turn errors into a message and an exit code; they do not catch panics to continue.
6. **Allocation baseline.** The workspace forbids `unsafe`, and a counting `GlobalAlloc` needs it, so the counter lives in the tooling crate `spikes/alloc-bench` with its own lints, never linked into an engine crate (`cargo test -p alloc-bench -- --nocapture`). A headless `Runtime` on `NullBackend` with one mesh and one draw, debug build, 200 frames after 20 warm-up frames: **7 allocations and 1762 bytes per frame** (windows, 2026-12-11). That is the number any per-frame arena must beat; a real scene on the wgpu backend allocates more (not measured: it needs a GPU).

## Alternatives Considered

- A counting global allocator in the engine behind a feature: needs `unsafe` in an engine crate and a cost on every allocation; rejected for P0.
- A crash-reporting crate (backtrace capture, minidumps): new dependency, native code, and the std backtrace is enough for a text report.
- Writing the report from a signal or structured-exception handler (native crashes, stack overflow): out of scope, needs `unsafe` and platform code.

## Consequences

- Only Rust panics are reported; aborts, stack overflows and driver crashes leave no report. A panic while the process is out of memory may fail to write.
- The frame number is the last frame started, not necessarily the one that panicked on another thread.
- No jobs counter: queued closures have no known size. The jobs counters of ADR-0051 stay counts.
- The ring and counters are process-global (one engine per process is assumed, as for tracing).
- Reports contain file paths from the backtrace and the adapter name; they are not uploaded anywhere.

## Evidence

- `crates/engine-diagnostics/tests/crash_report.rs` (subprocess: default output kept, report fields, idempotent install, two panics, no hang), `crash::tests` (report renders with the ring and adapter locked), `memory::tests`, `engine-sdk/tests/crash_hook.rs` (frame recorded), `spikes/alloc-bench/tests/frame_allocations.rs` (baseline).

## Amendment (Phase 51 review)

At most 16 reports are written per process (job workers catch panics, and each caught panic also reaches the hook) and the panic message is cut at 8 KiB; the backtrace is not capped.
