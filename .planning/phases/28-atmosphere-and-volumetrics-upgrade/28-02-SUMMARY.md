# 28-02 Summary: Compute atmosphere tables

Requirement: ATM-02

`atmo_compute.rs` builds the transmittance and multiple-scattering tables and a sky-view table with three kernels on the Phase 23 framework (`atmosphere-trans-cs`, `-ms-cs`, `-skyview-cs`); f32 buffers feed the next kernel and f16-packed buffers are copied into the existing table textures, so the sky pass is unchanged. `AtmosphereSettings::compute_tables` (default false) selects it; the fragment build remains the default and the fallback (`disable_atmosphere_compute` test hook; note `ARC_GPU_CAPS=none` leaves compute enabled because compute is not an optional device feature). Rebuilds only when `table_key()` changes (sky-view: camera radius and sun cosine quantised). Timings: the existing `atmosphere-luts` stamps bracket the dispatches on a rebuild.

Evidence (`atmosphere_compute_gpu`): GPU vs CPU reference transmittance 1.1e-3, multiple scattering 6.3e-3, sky-view 4.2e-2 worst relative (rows within 0.03 of the horizon excluded: f32 grazing-ground discriminant noise); compute vs fragment tables 1e-3 / 1.7e-3; fallback tables equal bit for bit. Full engine-render-wgpu suite passes.
