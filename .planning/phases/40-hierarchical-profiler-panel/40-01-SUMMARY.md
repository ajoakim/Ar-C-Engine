---
phase: 40
plan: 01
requirements-completed: [SPAN-01, SPAN-03]
---
# 40-01 summary: span ring, aggregation and bench

**Built:** `engine_diagnostics::spans` (`SpanProfiler`, `SpanRingLayer`, `SpanRecord`, `SpanLine`, `aggregate`, `env_enabled`), global ring attached by `init` (`ARC_PROFILER=1`), `DiagnosticsSnapshot::profiler`, `tests/span_ring_bench.rs`.

**Evidence:** unit tests (disabled stores nothing, ring bounded with drop count, depth, thread roots, orphan record, stop keeps records, aggregation self time); bench in release: 91 ns baseline, 68 ns disabled, 248 ns enabled per span.

**Deviations:** Tracy/puffin export dropped (no new dependencies).
