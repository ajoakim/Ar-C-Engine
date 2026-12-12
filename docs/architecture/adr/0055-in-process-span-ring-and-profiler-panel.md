# ADR-0055: In-process span ring and profiler panel

- Status: accepted
- Date: 2026-12-11
- Requirement/Phase: SPAN-01 to SPAN-03 / v1.7 Phase 40 (backlog 999.33)
- Related: ADR-0051 (jobs), ADR-0054 (crash report), `.planning/research/engine-architecture-review.md` section 5.3

## Context

`FrameTimingLayer` sums span time per name: it cannot show nesting, threads or what one frame looked like. Jobs, streaming and the frame stages already emit `tracing` spans, but nothing put them on one timeline.

## Decision

1. **Ring.** `engine_diagnostics::spans::SpanProfiler` holds a fixed-capacity ring (default 8192) of `SpanRecord { name, depth, thread, start_ns, dur_ns }` behind a mutex; the oldest record is dropped and counted when full. `SpanRingLayer` records a span on exit, timed enter to exit with `Instant` on the thread that ran it. `init` attaches the process-wide ring (`SpanProfiler::global`).
2. **Off by default and free when off.** The layer reads one relaxed atomic on enter and exit and stores nothing while disabled (no span extension, no clock read). `ARC_PROFILER=1` turns the global ring on at `init` and adds `engine_jobs=trace` to the filter, because job spans are trace level.
3. **Aggregation.** `aggregate` builds a per-thread call tree (same name under the same parent summed: count, total, self time; siblings by total time). A record whose parent was evicted becomes a root.
4. **Emitters.** Already there: `engine_frame`, `module_update`, `render_frame`, `job`. Added: `app_update`, `engine_tick`, `extract`, `build_packet`, `submit` (frame stages in `Runtime`), `streaming_update` (`StreamManager::update`). Render pass names are runtime strings and span names are static, so individual passes are not spans; per-pass GPU time stays in the overlay rows.
5. **Panel.** `DiagnosticsSnapshot::profiler()` copies the global call tree into `snapshot.spans` (nothing when off); `debug_ui::panel` draws a collapsing "profiler" section (indent, name, count, total, self; roots tagged with the thread; 40 rows). The planetary overlay calls `.profiler()`; other apps opt in the same way.
6. **Cost.** `crates/engine-diagnostics/tests/span_ring_bench.rs`, release build, windows, 200k spans: baseline registry 91 ns per span, layer disabled 68 ns (no measurable difference), layer enabled 248 ns (about 160 ns added). Test budgets are looser (disabled under 1 us extra, enabled under 20 us extra) so an unoptimised build passes.

## Alternatives Considered

- Tracy or puffin export through the `profiling` facade: new dependencies and a viewer outside the engine; dropped for P0 (the ring is readable by any exporter later).
- Per-thread rings without a lock: more code for a feature that is off by default; the mutex push is about 160 ns.
- Timing on span close (as `FrameTimingLayer`): counts time a span is open but not running; enter/exit matches what the thread did.

## Consequences

- With many job spans per frame the ring covers only the last frame or two; raise the capacity with a custom `SpanProfiler` if needed.
- The ring is process-global and unsynchronised across threads beyond the mutex; enabling it adds mutex contention on hot worker threads.
- Spans are not correlated across threads (a job is a root on its worker) and carry no field values.
- The panel shows totals over the ring window, not per-frame bars; no flame graph or pause/scrub.

## Evidence

- `spans::tests` (disabled records nothing, ring bounds, nesting depth, thread roots, orphan record, stop keeps records, aggregation), `engine-diagnostics/tests/span_ring_bench.rs`, `engine-sdk/tests/profiler_spans.rs` (frame stages nest under `engine_tick`), `debug-ui` tests (row text, tessellation).
