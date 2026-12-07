# ADR-0042: Generic atmosphere description, compute-built tables and aerial perspective

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: ATM-01 to ATM-05 / Phase 28
- Related: ADR-0035 (compute framework), ADR-0019

## Context

Phase 15 built the limb and LUT atmosphere with fragment-built tables, driven by `AtmosphereSettings` (a sphere radius, a camera-relative centre, Rayleigh/Mie/ozone layers, a sun). Phase 28 needs it usable in a conventional scene, built faster in compute, and supplied per planet archetype without the core knowing planets.

## Decision

**One generic interface (ATM-01).** `AtmosphereSettings` stays the description: it contains no topology, only a sphere and density layers. Two defaulted fields were added, `aerial_distance_scale` (1 = physical) and `compute_tables` (false). Defaults leave every golden bit-identical.

**Compute tables (ATM-02).** With `compute_tables` and compute support, kernels `atmosphere-trans-cs`, `atmosphere-ms-cs` and `atmosphere-skyview-cs` build the transmittance (256x64), multiple-scattering (32x32) and sky-view (96x48) tables into f32 storage buffers plus an f16 copy that is copied into the existing table textures, so the sky pass is unchanged. `atmosphere_ref` is the CPU twin (same quadrature) and the parity test compares them. Tables rebuild only when `table_key()` changes (the sky-view on a quantised camera radius and sun elevation). Without compute the fragment tables run, bit-identical to before.

**Aerial perspective and seamless sky (ATM-03).** The sky pass already attenuates and in-scatters scene geometry; `aerial_distance_scale` multiplies only the geometry path length so a 100 m scene can show kilometres of haze (a stylisation). `AtmosphereSettings::ground_scene` places the planet below a ground plane. The sky has no step across the atmosphere top.

**Archetypes (ATM-04).** `planetary-app::archetype_atmosphere` owns the per-archetype parameters (rocky and ice airless: none; desert: thin; earth-like) and returns generic settings. The core has no archetype knowledge.

**Sun light consistency (ATM-05).** `AtmosphereTables::sun_light` gives the directional light colour and ambient from the same CPU tables, so shadows, ground light and sky agree at sunset, and the planet's own shadow darkens the light below the horizon.

## Alternatives Considered

- The sky-view table as the sky source: deferred (the table is built and tested but not consumed by the fog or sky).
- A separate planet-aware atmosphere type in the core: rejected, breaks core independence.

## Consequences

- Compute tables time only on rebuilds. The sun disc is a small white dot after tone mapping.

## Evidence

`atmosphere_compute_gpu.rs` (parity, fallback), `gpu_atmosphere.rs` (aerial perspective, seam, shadowed floor, sunset set), planetary-app `archetype_atmospheres_are_thin_or_absent_and_valid` and unchanged goldens.
