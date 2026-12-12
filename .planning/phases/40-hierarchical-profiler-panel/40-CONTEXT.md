# Phase 40: Hierarchical profiler panel - Context

**Gathered:** 2026-12-11
**Status:** Ready for planning
**Mode:** Autonomous run; decisions from ROADMAP Phase 40, REQUIREMENTS SPAN-01..03, backlog 999.33, `.planning/research/engine-architecture-review.md` section 5.3, ADR-0051..0054, project-conventions.

<domain>
## Phase Boundary
`engine-diagnostics` (new `spans` module, ring layer added by `init`, `DiagnosticsSnapshot::profiler`), `debug-ui` (profiler rows in the panel), span emitters in `engine-sdk` (frame stages), `engine-streaming` (update) and the existing job span, the planetary overlay snapshot (one call), a bench test, docs and ADR-0055. No Tracy or puffin export (the backlog said optional; dropped to keep dependencies at zero).
</domain>

<decisions>
## Implementation Decisions
- **Source of spans.** The existing `tracing` spans. A `tracing_subscriber` layer (`SpanRingLayer`) records a span when it exits: name, depth (ancestor count), thread number, start and duration, timed enter to exit with `Instant` inside `engine-diagnostics` (where `FrameClock` and `FrameTimingLayer` already read the clock; the wall-clock policy files are unchanged).
- **Ring.** `SpanProfiler`: `Arc` handle with an `AtomicBool` enabled flag and a `Mutex<VecDeque>` of fixed capacity (default 8192) that drops the oldest and counts drops. Disabled path: one relaxed load per enter and exit, nothing stored (no extension, no clock read).
- **Aggregation.** `aggregate(records)` builds a per-thread call tree: same name under the same parent is summed (count, total, self time), siblings sorted by total. Records whose parent was evicted become roots. Spans never cross threads, so a job on a worker is its own root.
- **Emitters.** Existing: `engine_frame`, `module_update`, `render_frame`, `job` (trace level). New: `app_update`, `engine_tick`, `extract`, `build_packet`, `submit` in `Runtime::run_stages`, `streaming_update` in `StreamManager::update`. Render pass names are dynamic strings and spans need static names, so passes appear through `submit` (GPU per pass times stay in the overlay `pass_ms` rows).
- **Switch.** Off by default. `ARC_PROFILER=1` enables the global ring at `init` and widens the filter with `engine_jobs=trace` so job spans exist. Apps opt in to showing it by appending `.profiler()` to their snapshot (planetary overlay does); the panel draws nothing when the snapshot has no span rows.
- **Panel.** `debug-ui::panel` draws a collapsing "profiler" section: indent by depth, name, count, total ms and self ms, roots tagged with the thread number, at most 40 rows.
- **Measure.** `tests/span_ring_bench.rs` times a span with no layer, a disabled layer and an enabled layer; the budget assert is generous (disabled under 1 us extra, enabled under 20 us extra in an unoptimised build); release numbers go in the ADR.
- No new dependencies (`tracing` added to `engine-streaming` is a workspace crate already in the lock file).
</decisions>
