# Phase 116: verification

`cargo test -p engine-render --lib dof`; `cargo test -p engine-render-wgpu --test finish_gpu` on the hardware adapter and with `ARC_SOFTWARE=1` (worst difference 0.62 and 0.74 of 255, tolerance 3); frame-graph unit tests for every grade/TAA/dof combination; `cargo test -p planetary-app --test parity_table`.
