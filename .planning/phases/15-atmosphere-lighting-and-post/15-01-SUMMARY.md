---
phase: 15-atmosphere-lighting-and-post
plan: 01
status: complete
---

# 15-01 Summary: HDR pipeline, exposure, tone mapping, bloom, black space with stars

## What was built

- `engine-render`: `PostSettings` (exposure in EV, `Tonemap` Aces/Reinhard/Clamp, bloom strength, saturation, contrast, stars, inverse view-projection and near plane filled by the runtime), CPU reference of the curves with tests (monotone, finite, 0 maps to 0, ACES mid grey, grading bounded, huge inputs stay finite), `RenderBackend::set_post` (default no-op, so `NullBackend` and every other implementer are unchanged), `SceneState::post` (default `None`).
- `engine-render-wgpu`: a post chain behind `set_post(Some(..))`. Scene passes render into Rgba16Float with the existing reverse-Z `Depth32Float` (now also sampleable); pipelines are compiled for the HDR format lazily on first use (the LDR pipelines and the `None` path are untouched, so every golden is bit-identical; `post_off_after_on_restores_the_legacy_image_exactly` proves switching back). Passes: sky/space composite (depth 0 = black space plus a procedural star field), 13-tap downsample and tent upsample bloom (Jimenez, SIGGRAPH 2014 Advances in Real-Time Rendering course; Karis-style luminance weight on the first level), tone map (Narkowicz ACES fit) with saturation and contrast grade writing the display target (sRGB encode by hardware); the debug overlay still paints on the display target after the chain.
- Scene-referred scale recorded: a white Lambertian surface facing the sun reads about 1 before exposure (half floats top out at 65504, so physical lux would overflow).
- `planetary-app`: `AppSettings::{post, exposure_ev, sun}` (post default off so headless runs and goldens are unchanged), `SunSetting` (`follow`, `fixed:x,y,z`, `subsolar:lat,lon`; parsed and tested), example flags `--no-post`, `--exposure <ev>`, `--sun <...>` (post on by default for windowed flights), docs literals in `docs/sdk-usage.md` and the app README.
- Review harness `planetary-app/tests/orbit_review.rs` (ignored): a pose table (latitude, longitude, altitude, aim, sun, including `local:elevation,azimuth` suns) on the dataset Earth that holds each pose until the drawn cut equals the wanted cut and writes PNGs; `pose_camera` unit-tested.

## Findings worth keeping

- The software adapter (WARP) crashes with STATUS_ILLEGAL_INSTRUCTION on a rolled integer loop in the star function (any loop that wraps a function call with signed index arithmetic); the star cells are unrolled. Float-counter loops in the atmosphere passes run fine on WARP.
- The first review render (before the atmosphere) showed what the user complained about: black space and stars are right, but the planet is a lit disc with no limb, no haze and a coast made of whole hexagons.

## Verification

`cargo test -p engine-render -p engine-render-wgpu -p engine-sdk`, `post_gpu` GPU tests (4) pass on the hardware adapter and on WARP (`ARC_SOFTWARE=1`); fmt, clippy -D warnings (on the touched crates, `--no-deps`), check-deps, check-canary, cargo deny OK.
