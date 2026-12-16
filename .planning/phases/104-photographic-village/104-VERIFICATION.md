# Phase 104: verification

Per-surface sets, tints, real-world repeat, per-building texture phase, crevice dirt and moss, --procedural-textures and --photo-assets, look unit test. Verified by `cargo test -p conventional-3d --test photo_sources`, `-p village-demo`, `-p engine-render grade`, `-p engine-render-wgpu --test finish_gpu` (hardware and `ARC_SOFTWARE=1`), clippy, `cargo xtask check-deps` and rendered pictures read with the image viewer.
