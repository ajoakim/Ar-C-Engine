# Phase 63 context

Goal: the physics stays correct and reproducible (GAT-01..04). Decisions in ADR-0079: replay trace files with per-step hashes, a CPU ray traced pool picture gate, benches in `*_bench`/`step_bench` files, an allocation test in `spikes/alloc-bench` (the only crate allowed `unsafe`; its allocator moved into the lib), and optimised dev profile for physics crates so the 26 s golden runs in 3.8 s inside `cargo test`.
