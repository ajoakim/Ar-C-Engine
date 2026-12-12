# Phase 39 review: Panic hook, crash report and CPU memory accounting

Reviewed 2026-12-12 in Phase 51 (QA-01). Read-only review by a gsd-code-reviewer agent (code read, nothing compiled or run by the reviewer), each finding re-checked by the author before fixing. Not a substitute for a second human review.

Scope: crates/engine-diagnostics/src/crash.rs, memory.rs, snapshot.rs, tests/crash_report.rs; spikes/alloc-bench.

## Findings

| Id | Severity | Where | Problem | Resolution | Status |
|---|---|---|---|---|---|
| 39-W1 | warning | crash.rs write_report | The hook also fires for panics the job system catches, so every caught panic wrote a new crash-*.txt (unbounded files); the panic message had no size cap. | At most 16 reports per process; message cut at 8 KiB on a char boundary; tests caught_panic_flood_writes_a_bounded_number_of_reports (subprocess) and huge_panic_message_is_truncated_on_a_char_boundary; ADR-0054 and limitations amended | fixed |
| 39-I1 | info | crash.rs backtrace | Backtrace text is not capped (bounded by stack depth). | none | left |

## Examined and found clean

memory.rs counters (saturating, sorted, try_all while locked); report rendering with locked log and adapter; idempotent install; alloc-bench; env var names (ARC_CRASH_REPORT, ARC_CRASH_DIR) are in docs.

## Not examined

The reviewer did not compile or run anything. See Gaps in 39-VALIDATION.md for what the tests do not cover.
