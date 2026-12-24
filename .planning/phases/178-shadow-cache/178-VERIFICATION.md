# Phase 178 verification

- Unit tests: cache keeps a cascade under small motion, refits on a jump, age limit, defaults draw everything; local tile age and move.
- `shadow_cull_gpu.rs`: static camera cached picture bit-identical with fewer draws; moving camera within 2 per cent of channels (0.06 per cent measured).
- Benchmarks and live run: ADR-0150.
