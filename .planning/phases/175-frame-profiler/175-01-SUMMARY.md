# Plan 175-01 summary

Done. The first measurement (before any fix, 1920x1080, tour frames) found 64 ms of GPU time per frame: local shadows 30 ms, cascades 16 ms, instanced draw 12 ms, scene 5 ms, with 5311 draw calls and 327 million triangles submitted. Numbers and method: docs/sdk-usage.md (Frame profiler section) and ADR-0149.
