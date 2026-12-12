---
phase: 37
plan: 02
requirements-completed: [EVT-03]
---
# 37-02 summary: benchmark, ADR-0052, docs

**Built:** `crates/engine-sdk/tests/events_bench.rs`, ADR-0052 (+ index), `docs/sdk-usage.md` section, `docs/limitations.md` entry.

**Evidence (release, dev machine, informational):** 20 000 entities: world update 88.9 ns/entity (1.78 ms/frame); 2 000 events/frame: 11.7 ns/event (0.023 ms/frame), about 1 percent of the world update.

**Deviations:** none.
