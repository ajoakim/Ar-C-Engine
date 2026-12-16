# Phase 106: verification

Pictures re-rendered (scripts/village_pictures.py), compared with the reference photographs, wiki, README, limitations, audit, archive, local tag v1.19. Verified by `cargo test -p conventional-3d --test photo_sources`, `-p village-demo`, `-p engine-render grade`, `-p engine-render-wgpu --test finish_gpu` (hardware and `ARC_SOFTWARE=1`), clippy, `cargo xtask check-deps` and rendered pictures read with the image viewer.
