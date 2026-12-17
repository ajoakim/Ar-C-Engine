# Phase 124: cumulus clouds

`CloudSettings::cumulus` switches the layer density to `cumulus_density` (`cloud_shape.wgsl`, CPU twin in engine-render, compute parity on hardware and WARP, row in `CORE_KERNEL_PARITY`). The village noon sky uses it with a 2.4 km deep, 24-step layer. ADR-0132.
