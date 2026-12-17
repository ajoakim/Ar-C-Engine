# Phase 120: verification

`cargo test -p engine-render --lib ssr`; `cargo test -p engine-render-wgpu --lib ssr` (hardware and WARP, worst difference 1.6e-7 and 1.5e-8, asserted at 1e-4); frame-graph order test; `cargo test -p village-demo --test gpu_village wet_cobbles` (hardware and `ARC_SOFTWARE=1`: the paving changes in 73 to 75 percent of its pixels with the pass on); `cargo test -p planetary-app --test parity_table`; renders of `cobbles` and `street` (wet) with `--ssr 0` and `--ssr 1` viewed.
