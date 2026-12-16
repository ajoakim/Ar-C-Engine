# Phase 112: verification

`ARC_SOFTWARE=1 ARC_REQUIRE_ADAPTER=1 cargo test -p village-demo --locked --test gpu_village -- --test-threads=1` on WARP (8 passed in 505 s, 8 m 30 s with the build; CI run 49705526375 took 22 m 53 s), the same on the Intel Arc with the sweep forced once (every stage `same`, no optional features: 4 channels differ by one level), clippy with warnings denied, `cargo test -p village-demo --lib --test usage_doc`.

On the Intel Arc (hardware sizes, three frames, repeats of mill, square and tavern): 8 passed in 195 s. `image_diff` with `ARC_REQUIRE_GOLDENS=1` on WARP after the opt-level change: 11 passed.
