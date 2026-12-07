# 28-04 Summary: Froxel volumetric fog

Requirements: VOL-01, VOL-02 (CPU reference and temporal reprojection; the TAA composition image is in 28-05)

`engine-render::fog` holds `FogSettings`, `FogLayer` (the generic density-layer interface), `henyey_greenstein`, `fog_scatter` and `fog_integrate_ray`. `engine-render-wgpu::fog` builds three `Kernel`s (`fog-inject`, `fog-light`, `fog-integrate`) and the `fog-apply` blend pass, all behind `PostSettings::fog` (None by default, no pass exists then); `Kernel` gained `DepthArray` and `SamplerComparison` bindings for the cascade map. The light kernel uses the frame's sun, the cascade shadow map (the lit shader's cascade choice and blend), the uniform light list or the Phase 26 pool and cluster lists, a constant ambient, and blends with the previous volume reprojected through `prev_view_proj` and `camera_motion_m`, with a per-frame Halton jitter of the depth inside each slice; the history is dropped on `history_reset`, a resize, a grid change and any frame without fog. Frame graph: `fog-inject`, `fog-light`, `fog-integrate` after `as-build`, `fog-apply` after `sky` (36 passes, `PassTimeList::CAPACITY` and `MAX_TIMED_PASSES` raised to 48). Without compute the fog is skipped.

Evidence (`fog_gpu`): GPU volume equals the CPU ray integration to 2e-6 relative on five columns; the apply pass matches the closed form (0.745 vs 0.757, within the interpolation tolerance) and fogs sky pixels; zero density and no-compute frames are bit-identical to the fog-free frame; the history pulls a changed medium back (T 0.0185 between fresh 0.0069 and old 0.369) and a reset equals a fresh frame exactly.

Commit: feat(28): froxel volumetric fog with inject, light and integrate compute kernels, temporal reprojection and CPU reference (VOL-01, VOL-02)
