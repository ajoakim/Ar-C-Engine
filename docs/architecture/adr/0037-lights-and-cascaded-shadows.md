# ADR-0037: Light model, cascaded shadows and contact shadows

- Status: accepted
- Date: 2026-12-06
- Requirement/Phase: LIGHT-01, LIGHT-02, SHAD-01..SHAD-06 / Phase 25
- Related: ADR-0001 (reverse-Z), ADR-0034 (render graph), ADR-0036 (instancing)

## Context

The engine had one directional light and no shadows. The conventional scene needs point and spot lights and sun shadows from a 10 cm prop to a 100 m wall; the planetary app needs surface shadows near the ground. engine-render must stay free of GPU types and of planet knowledge.

## Decision

1. **Lights.** `engine_render::Light` (Directional, Point, Spot; colour, intensity, range, cone angles) is declared on scene items and extracted (`extract_lights`, at most 16) into camera-relative `ExtractedLight`s. They reach the backend through the defaulted one-shot method `RenderBackend::set_lights`, so `FramePacket` and the goldens are unchanged. Per light: colour * intensity * attenuation * spot * max(n.l, 0), attenuation = w^2 / max(d^2, 0.01) with w = clamp(1 - (d/range)^4, 0, 1), spot = smoothstep(cos_outer, cos_inner, cos_angle). The CPU twin `light_irradiance` is the test oracle (GPU parity 0.51/255).
2. **Cascaded sun shadows (off by default, `SceneState::shadows`).** Practical split scheme (lambda blend of uniform and logarithmic), a bounding-sphere fit per cascade (stable under camera rotation), an orthographic light matrix in camera-relative space and texel snapping computed in f64 from the camera world position (no shimmer). Cascades are layers of one depth array texture rendered by the `shadow-cascades` graph pass (one depth-only pass per cascade over all lit draws and all instances, plain, morph, morph-colour and instanced layouts). Only the primary directional light casts; unlit draws do not.
3. **Sampling.** 3x3 hardware comparison PCF, normal-offset bias scaled by sin(theta) and depth bias scaled by (1 + tan(theta)), a blend over the last `blend_fraction` of each slice. `debug_tint` colours the cascades. Deferred (atmosphere) path: the albedo is scaled by mix(1 - 0.8 * strength, 1, visibility), an approximation because the sky and aerial perspective are not shadowed.
4. **Contact shadows (off by default, `SceneState::contact_shadows`).** The `contact-shadows` graph pass ray-marches the depth buffer toward the sun (16 steps, 0.6 m, noise offset) and multiplies the scene colour; sky and back-facing pixels are skipped. It adds detail below one shadow texel.
5. **Planetary feed (SHAD-06).** The planetary app only sets the generic settings: `shadow_settings_for_altitude` returns reach (300 m to 6 km growing with altitude), caster distance 2 km and a strength that fades to zero over the upper 40 percent of `--shadow-altitude` (default 5 km), and nothing above it. engine-render contains no planet types.

## Consequences and limits

- Flags and env vars: `basic_scene --shadows --contact-shadows --shadow-res --shadow-distance`; `planetary_flight --shadows --shadow-altitude`; tests write PNGs to `ARC_SHADOW_PNG_DIR`.
- Point and spot lights do not cast shadows; no per-cascade caster culling (every caster is drawn per cascade); no shadow on the sky or on the atmosphere composite beyond the albedo scaling; the sun must be the scene's primary light.
- Frame graph has 20 passes; shadow resolution is a power of two from 256 to 8192 (otherwise `InvalidLight`).
- GPU tests skip on software and paravirtual adapters.
