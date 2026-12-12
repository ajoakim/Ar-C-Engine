---
phase: 39
plan: 02
requirements-completed: [CRASH-01, CRASH-02, CRASH-03]
---
# 39-02 summary: SDK wiring, feed, baseline, docs

**Built:** `run_app` installs the hook (`ARC_CRASH_REPORT=0` opts out, `ARC_CRASH_DIR`), `Runtime::frame_with` records frame and dt, adapter recorded at start, SDK re-exports, `streaming.cpu` fed by planetary-terrain, planetary overlay snapshot shows memory gauges, `spikes/alloc-bench` (baseline 7 allocations and 1762 bytes per headless frame), ADR-0054 with the written error policy, sdk-usage, limitations, `.gitignore` for `crash-reports/`.

**Deviations:** no `AppConfig` field for the opt-out (env only; the planetary example builds the config exhaustively). No jobs counter (no meaningful byte size). The allocation counter is a tooling crate because the workspace forbids `unsafe`.
