# Phase 105: verification

Film grain and chromatic aberration in the grade pass with CPU twin and GPU parity tests on the software adapter, enforcing CI step, village flags; depth of field not done (ADR-0115). Verified by `cargo test -p conventional-3d --test photo_sources`, `-p village-demo`, `-p engine-render grade`, `-p engine-render-wgpu --test finish_gpu` (hardware and `ARC_SOFTWARE=1`), clippy, `cargo xtask check-deps` and rendered pictures read with the image viewer.
