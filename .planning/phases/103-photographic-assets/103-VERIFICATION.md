# Phase 103: verification

16 CC0 Poly Haven sets (1K) under assets/photo with source.ron sidecars, scripts/fetch_polyhaven.py, photo_pack loader, photo_sources test (ADR-0114). Verified by `cargo test -p conventional-3d --test photo_sources`, `-p village-demo`, `-p engine-render grade`, `-p engine-render-wgpu --test finish_gpu` (hardware and `ARC_SOFTWARE=1`), clippy, `cargo xtask check-deps` and rendered pictures read with the image viewer.
