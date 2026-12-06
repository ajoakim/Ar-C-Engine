# 25-01 Summary: light declaration and extraction

- `engine-render/src/light.rs`: `Light` (Directional, Point, Spot), validation, `extract_lights` (camera-relative in f64, at most `MAX_LIGHTS` = 16), `ExtractedLight`, CPU twin `attenuation`, `spot_factor`, `light_irradiance`; the module doc is the BRDF input contract.
- `RenderScene.lights`, `RenderBackend::set_lights` (default no-op; `NullBackend::lights()` records), `SceneState.lights`, runtime hand-off. Deviation from the plan text: the shadow frame gets its own `set_shadows` method in 25-03 instead of a combined `set_lighting`.
- Tests: 5 unit tests in `light::tests` (cone edges, attenuation, camera-relative at 1e6, rejection, contract), 2 SDK tests in `headless_lit.rs` (lights reach the backend camera-relative; none sent without lights).
