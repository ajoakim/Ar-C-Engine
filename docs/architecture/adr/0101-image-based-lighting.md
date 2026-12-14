# ADR-0101: Image-based lighting

Status: accepted (Phase 85, IBL-01..03)

## Context

The lit shader's ambient was a constant colour (or a baked L1 probe volume, ADR-0038) and its PBR reflection of the environment was a two-tone hemisphere around that colour (`environment`, ADR-0080). Water, metal and glossy props reflect the sky, so the demonstration scenes need an environment that has a horizon, a ground and a bright sun side.

## Decision

`engine_render::Environment` (CPU truth, no GPU type) and one storage buffer in the lit shader.

- **Content.** Nine spherical-harmonic coefficients of the irradiance (already convolved with the cosine lobe and divided by pi, so an albedo-1 surface under a constant sky `L` shades to `L`) and the specular radiance prefiltered at five roughness levels (0, 0.25, 0.5, 0.75, 1) in octahedral maps of 32, 32, 16, 8 and 4 texels per side (2 384 texels, 38 KB, one `array<vec4<f32>>` binding, group 0 binding 11). Level 0 is the radiance itself; the others are a Phong-style lobe average (exponents 200, 30, 6, 1, chosen to match the half-width of GGX at those roughnesses) over 8 192 Fibonacci directions. A sun disc is therefore not resolved by the specular map (it shows as a glow of the sample spacing, 1.6 degrees); the direct light handles the sun.
- **Sources.** `Environment::from_radiance(&dyn Fn(Vec3) -> Vec3)` and `from_equirect(width, height, rgb f32)`. `SkyGradient` is a small analytic sky for scenes and tests. Negative or non-finite radiance is an error. Building costs about 0.1 s in a release build and is done at load, not per frame.
- **Lookup.** `irradiance(n)` and `specular(dir, roughness)`: the same arithmetic in `lit_textured.wgsl` (`ibl_irradiance`, `ibl_specular`), `+ - * /`, `floor` and `mix` only. The octahedral map folds across its borders so bilinear taps do not seam; levels blend linearly in roughness.
- **Use.** `ambient_at` returns the baked probe volume when one is bound, else the environment's irradiance, else the constant ambient. The PBR branch takes its base reflection from `ibl_specular(r, roughness)` and its clear-coat reflection from `ibl_specular(r, coat_roughness)` when an environment is on; with none, both are the old hemisphere, byte for byte (the existing `pbr_gpu` and `image_diff` tests pass unchanged). A plain (non-PBR) texture takes the diffuse term only.
- **Plumbing.** `SceneState::environment: Option<Arc<Environment>>` and `ibl: IblSettings { enabled (default false), intensity }`; the runtime hands an `IblFrame` to the backend with the other lighting parts (`LightingFrame::ibl`); the backend uploads the words when the environment's id changes and writes the intensity into `ExtUniform.probe_params.y` (0 = off), so the uniform keeps its 272 bytes.
- **Parity.** `engine-render-wgpu/tests/ibl_gpu.rs` renders a quad under the environment alone and compares seven pixels with `pbr_shade_ibl` within 3 of 255 (worst seen 0.6 on the hardware adapter) for a rough dielectric, a smooth coated metal with a tilted normal, seven roughness levels from 0 to 1 and a plain texture; a control frame without the environment is black. The tests run on the hardware and the software adapters. `conventional-3d/tests/gpu_ibl.rs` draws the sphere sheet (`docs/images/ibl-sheet.png`).
- **CPU tests.** A constant sky gives that constant for irradiance and every roughness; a linear sky `1 + 0.5 y` gives its analytic irradiance within 0.5 percent; prefiltering keeps the mean within 8 percent; the octahedral encode round-trips; equirect input; determinism.

## Not done

- No dynamic update (a day cycle rebuilds the environment: 0.1 s) and no environment capture from the scene (reflection probes); no per-object parallax or local probes.
- No specular occlusion from the environment's visibility beyond the occlusion map, no horizon fade, no multi-scattering energy compensation of rough metals (they darken slightly).
- L2 irradiance rings around a very bright sun (negative lobes are clamped to 0); the sun's own light is the directional light.
- Level resolution is small: roughness 0 reflects at 32 x 32 texels per octahedral face-pair, so a mirror shows the sky softly; sharp mirrors need a cube map (backlog).
- Not used by the planetary atmosphere composite or by shaders other than `lit_textured` (the HDR atmosphere path keeps its own sky).

## Consequences

The frame bind group has one more storage buffer (five in the fragment stage, limit 8). `ExtUniform.probe_params.y` is now meaningful: an app that wrote it directly (none does) would turn the environment on.
