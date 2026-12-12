---
phase: 39
plan: 01
requirements-completed: [CRASH-01, CRASH-02]
---
# 39-01 summary: crash and memory modules

**Built:** `engine_diagnostics::crash` (`install_crash_hook`, `CrashConfig`, `set_frame`, `set_adapter`, `RecentLogLayer`, report renderer) and `memory` (named byte counters), `DiagnosticsSnapshot::cpu_memory`, `ResidencyManager::cpu_used_total`. `init` now adds the recent-log layer.

**Evidence:** subprocess tests (default stderr kept, report fields, idempotent install, two panics, no hang), unit test rendering with ring and adapter locked, long-line truncation on a char boundary, memory and snapshot tests.

**Deviations:** none.
