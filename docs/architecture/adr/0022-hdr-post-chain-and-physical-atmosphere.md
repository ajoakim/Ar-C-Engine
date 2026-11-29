# ADR-0022: HDR Post Chain and Physically Based Atmosphere

- Status: proposed (until the user has flown it)
- Date: 2026-11-28
- Requirement/Phase: Phase 15 (user-prioritised)

## Context

[ADR-0019](0019-minimal-atmosphere-limb-ring.md) delivered the minimum atmosphere the render core allowed: an opaque ring mesh, a fog and a clear colour. It named the missing pieces itself (no shader hook, `REPLACE` blending only, every pass clears). The user then judged the orbit view as looking like a 1990s 3D model, with photographs of Earth from orbit as the comparison: a thin luminous atmosphere band against black space, a soft terminator, aerial perspective, ocean glint, clouds, filmic exposure and bloom.

## Decision

1. **Post is opt-in per frame and lives in the generic render crates.** `SceneState::post: Option<PostSettings>` reaches the backend through `RenderBackend::set_post` (default no-op). `None` keeps the previous code path bit for bit, so every golden and every headless run is unchanged. With `Some`, scene passes render into an internal Rgba16Float target with the existing reverse-Z depth, pipelines are compiled for that format on first use, and full-screen passes composite sky and atmosphere, add bloom and tone map to the display target. Nothing in `engine-render*` knows a planet: the atmosphere is a general `AtmosphereSettings` (radii, scattering and absorption coefficients, scale heights, phase asymmetry, ground albedo, sun) and the planetary extension supplies Earth-like numbers and the planet centre each frame.
2. **Scene-referred scale.** A white Lambertian surface facing the sun reads about 1.0 before exposure; the sun's irradiance in the atmosphere is `pi`. Half floats top out at 65504 and a physical lux scale would overflow, so absolute units are not used.
3. **One integrator for sky, limb and aerial perspective.** The composite pass reads the depth buffer: where nothing was drawn the ray shows sky, space, stars and the sun disc; where geometry was drawn its colour is attenuated and the in-scattered light is added. A per-pixel march (4 to 12 samples per half, quadratic spacing about the ray's closest approach to the planet centre) is fed by two precomputed tables built by fragment passes, so it also runs on software adapters: a transmittance table over (radius, view zenith) and a multiple-scattering table over (radius, sun zenith), in the parameterisation of Bruneton and Neyret 2008 and the approximation of Hillaire 2020, written from the papers. Hillaire's sky-view table and froxel volume were not used: the sky-view table blurs the limb band seen from orbit and the froxel volume reaches only tens of kilometres.
4. **Verification.** The transmittance table is checked against a CPU integral (1.2 percent worst), the zenith sky and a nadir aerial-perspective ray against a CPU single-scattering integral (the GPU adds the multiple-scattering term, 1.1 to 1.6 times), no NaN from the ground to 50000 km, on the hardware adapter and on WARP.
5. **Cost.** Reported from GPU timestamp queries when the adapter has them (`WgpuBackend::post_timings`): on an Intel Arc B580 at 1280x720 the atmosphere pass is about 0.5 ms, bloom 0.3 ms, tone map 0.06 ms.

## Consequences

- The ring mesh and the distance haze are not used when the physical atmosphere is on; they stay behind `--no-atmosphere` / `--no-post`.
- The terrain's own lighting still uses a constant sun colour and ambient (plan 15-03 moves sun extinction and sky ambient into it).
- The software adapter's shader compiler crashes on a rolled integer loop with a call inside (STATUS_ILLEGAL_INSTRUCTION); the star function is unrolled. Float-counter loops are fine.
