# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-06
**Milestone:** v1.4 Lighting and atmosphere
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: GPU-facing types stay in `engine-render-wgpu`; light, shadow, post and atmosphere settings and the graph stay GPU-type-free in `engine-render`; general lighting lives in the core renderer; planet-specific atmosphere parameters and the planetary sun/shadow ranges live only in the planetary extension; every new pass is a declared graph pass with a per-pass flag and GPU timing; every GPU path has a CPU twin or a reference check on the headless software adapter and degrades through the capability negotiation; new passes are off by default until a benchmark and an image review show they pay. No ECS, physics, scripting or editor is introduced. Design sources: `.planning/research/advanced-engine-roadmap.md` (B1, B3, B4, B6, B7, B8, C1 to C3, C6, GC5) and ADRs 0034 to 0036.

## v1.4 Requirements

### LIGHT: Light model (Phase 25)
- [x] **LIGHT-01**: A developer declares directional, point and spot lights in the scene description, and the extraction packet carries them without GPU types
- [x] **LIGHT-02**: The conventional scene shader evaluates all declared lights with one documented BRDF input contract, and the existing single-sun look is unchanged when only one directional light exists (image-diff golden)

### SHAD: Cascaded shadows (Phase 25, backlog 999.9 B1, B3)
- [x] **SHAD-01**: A directional light can cast shadows through a depth-only cascade pass declared in the render graph, with a per-pass flag and GPU timing
- [x] **SHAD-02**: Cascade splits are a pure CPU function of camera, light and settings, covered by unit and property tests (coverage, monotonic splits, stable texel snapping)
- [x] **SHAD-03**: Shadow sampling uses PCF with a slope and normal bias, shows no acne or peter-panning on the reference test scene, and blends between cascades without a visible seam
- [x] **SHAD-04**: Cascade extents and resolution are settings; the conventional scene shows shadows from centimetre props to hundreds-of-metre structures with cost reported per pass
- [x] **SHAD-05**: Screen-space contact shadows ray-march the depth buffer toward the light, run as a graph pass behind a flag, and add fine contact detail on the test scene
- [x] **SHAD-06**: The planetary extension supplies sun direction and shadow ranges to the generic shadow settings (no planet types in core); surface shadows render in the planetary app near the ground and are off at orbital altitude

### CLUS: Clustered lights (Phase 26, backlog 999.9 GC5)
- [x] **CLUS-01**: Light-to-cluster assignment runs in a compute pass on the compute framework, with a CPU twin and a parity test within a documented tolerance
- [x] **CLUS-02**: The lit shader reads per-cluster light lists, and 1000 point lights render in the test scene at the budget recorded in the phase, with the cull pass timed separately
- [x] **CLUS-03**: When compute is unavailable or the flag is off, a documented loop-over-lights fallback gives matching output within tolerance
- [x] **CLUS-04**: Point and spot lights may cast shadows from a bounded shadow-atlas budget (at most N shadowed local lights), selected by importance

### AO: Ambient occlusion (Phase 26, backlog 999.9 B6)
- [ ] **AO-01**: A depth- and normal-based GTAO pass runs as a graph pass with a flag, producing an occlusion texture consumed by the lit pass
- [x] **AO-02**: A spatial denoise keeps the AO stable on the test scene, with radius and intensity settings; a CPU reference of the horizon integral agrees with the shader on the software adapter within tolerance
- [x] **AO-03**: Reviewed offscreen images show AO in creases and under props with no halos at depth edges

### GI: Global illumination staging (Phase 26, backlog 999.9 B4)
- [x] **GI-01**: An ADR defines the GI stages (baked probes, dynamic irradiance probes, voxel or SDF, screen-space, hardware RT), what each needs from the renderer, and which are out of scope for v1.4
- [x] **GI-02**: Stage one is delivered: a low-order irradiance probe volume (baked or CPU-computed from the sky and sun) feeds ambient diffuse in the conventional scene, replacing the constant ambient term, behind a flag with the old term as fallback

### TAA: Temporal anti-aliasing and upscaling (Phase 27, backlog 999.10 C3)
- [x] **TAA-01**: Sub-pixel camera jitter (a documented low-discrepancy sequence) and per-pixel motion vectors for static and moving geometry are available through the render graph, and jitter is camera-relative so f64 precision is unaffected
- [x] **TAA-02**: A TAA resolve pass uses a history resource with reprojection and neighbourhood clamping, behind a flag, and reduces edge shimmer on a scripted camera path versus the non-TAA image (measured by the test)
- [x] **TAA-03**: A temporal upscaler renders the scene at a reduced internal resolution and resolves to display resolution, with a render-scale setting and a visible-quality review against native
- [x] **TAA-04**: History is invalidated and rejected on camera cuts, origin rebase, resize and disocclusion without ghost trails, shown by a scripted test

### OIT: Transparency (Phase 27, backlog 999.10 C6)
- [x] **OIT-01**: Weighted blended order-independent transparency (accumulation and revealage targets plus a resolve) renders overlapping transparent meshes in the conventional scene without sorting
- [x] **OIT-02**: Transparent geometry is depth-tested against opaque geometry, composes with TAA and exposure, and has a flag and per-pass timing

### GRADE: Image quality finish (Phase 27, backlog 999.10 C1, C2)
- [x] **GRADE-01**: The generic post chain gains a selectable tone-mapping operator set, a 3D colour-grading LUT and vignette as settings in `engine-render`, defaulting to the current look (image-diff golden unchanged by default)
- [x] **GRADE-02**: Auto-exposure by luminance histogram runs as a compute pass with a CPU twin and a parity test, and replaces the fixed exposure only when enabled

### ATM: Atmosphere interface and scattering (Phase 28, backlog 999.10 B7)
- [x] **ATM-01**: A generic atmosphere description (planet radius, layer densities, scattering and absorption coefficients, sun) lives in `engine-render` with no planet topology, and the existing limb and LUT atmosphere is expressed through it with unchanged goldens
- [x] **ATM-02**: Transmittance, multi-scattering and sky-view LUTs are built by compute passes on the compute framework with a CPU reference, a parity test and graph-pass timings, rebuilt only when parameters change
- [x] **ATM-03**: Aerial perspective applies to scene geometry in the conventional scene (outdoor test scene with a time-of-day sun), and the sky is continuous from ground to space with no seam at the atmosphere top
- [x] **ATM-04**: The planetary extension supplies planet atmosphere parameters (radius, scale heights, Rayleigh and Mie, ozone) per archetype through the generic description, and ice or airless worlds still show a thin or absent atmosphere
- [x] **ATM-05**: The atmosphere is shadowed and lit consistently with the cascaded sun shadows (no sky-lit floor in the planet's shadow), and the sun colour at the horizon is physically plausible in a reviewed sunset set

### VOL: Volumetric fog (Phase 28, backlog 999.10 B8)
- [x] **VOL-01**: A froxel volumetric fog with density, albedo and anisotropy settings is built in compute (inject, light with cascade shadows and clustered lights, integrate) as graph passes behind a flag, off by default
- [ ] **VOL-02**: The fog composes with the atmosphere aerial perspective and with TAA through a temporally reprojected volume, and has a CPU reference check for the integration along a ray
- [x] **VOL-03**: A reviewed light-shaft image in the conventional scene shows the sun through the cascade shadows, and per-pass GPU timings for inject, light and integrate are published
- [x] **VOL-04**: Raymarched cloud layers reuse the volume interface (decision recorded in an ADR: keep the Phase 15 planet clouds in the planetary extension, expose only the generic layer interface in core)

## Future Requirements

- Virtual shadow maps (B2), full dynamic GI stages two to five and hardware RT GI (B4), reflections (B5), area lights (B9)
- Depth of field, motion blur, SMAA and MSAA selection (C4, C5)
- Close GRAPH-02 transient pooling and PROF-01 RT-internal timings (v1.3 tech debt), GPU culling for planet patches
- PBR, IBL and surface meshes (backlog 999.8), shader hot reload and material variants (999.18, 999.26)

## Out of Scope

| Feature | Reason |
|---------|--------|
| Virtual shadow maps, virtualized geometry | Multi-year, needs virtual texturing (999.11) |
| Dynamic GI beyond probe stage one | Staged by ADR (GI-01); heavy and high risk |
| Vendor upscalers (DLSS, FSR binaries) | Own temporal upscaler only; avoid licence and native dependency |
| Hardware ray traced shadows or GI as a dependency | `EXPERIMENTAL_RAY_QUERY` is Vulkan-only; Phase 17 spike stays opt-in |
| Weather, seasons, full day-night simulation | Later phases; v1.4 only needs a sun direction input |
| GPU results in golden hashes | Float order differs across vendors; CPU stays the truth |
| ECS, physics, scripting, editor | Remain out of scope; ADR-0017 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| LIGHT-01, LIGHT-02 | Phase 25 | Complete |
| SHAD-01 to SHAD-06 | Phase 25 | Complete (see 25-VERIFICATION for limits) |
| CLUS-01 to CLUS-04 | Phase 26 | Complete |
| AO-01 | Phase 26 | Partial (composite after the lit passes, not read by the lit shader; 26-VERIFICATION.md) |
| AO-02, AO-03 | Phase 26 | Complete |
| GI-01, GI-02 | Phase 26 | Complete |
| TAA-01 to TAA-04 | Phase 27 | Complete |
| OIT-01, OIT-02 | Phase 27 | Complete |
| GRADE-01, GRADE-02 | Phase 27 | Complete |
| ATM-01 to ATM-05 | Phase 28 | Complete |
| VOL-01, VOL-03, VOL-04 | Phase 28 | Complete |
| VOL-02 | Phase 28 | Partial (TAA and CPU reference verified; fog plus atmosphere together not rendered) |

**Coverage:** 34 requirements, all mapped to exactly one phase.
