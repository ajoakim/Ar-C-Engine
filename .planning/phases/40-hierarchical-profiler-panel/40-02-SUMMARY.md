---
phase: 40
plan: 02
requirements-completed: [SPAN-02 (partial: render passes appear only under `submit`)]
---
# 40-02 summary: emitters, panel, docs

**Built:** spans `app_update`, `engine_tick`, `extract`, `build_packet`, `submit` in `Runtime::run_stages` and `streaming_update` in `StreamManager::update` (jobs, `engine_frame`, `module_update` already existed); `engine_sdk::{SpanProfiler, SpanLine, spans}`; collapsing profiler section in `debug_ui::panel`; planetary overlay snapshot appends `.profiler()`; ADR-0055, sdk-usage, limitations.

**Evidence:** `engine-sdk/tests/profiler_spans.rs` (stages nest under `engine_tick` in a headless runtime), debug-ui row text and tessellation tests, docs_policy.

**Deviations:** individual render passes are not spans (static names only); they appear under `submit`.
