# ADR-0103: Water surface

Status: accepted (Phase 87, WTR-01..03)

## Context

The demonstration scenes need ponds, a moat and a river. Water was a flat tinted colour on the planet only; the conventional scene had nothing.

## Decision

A water plane is a pass of the HDR post chain, configured by `PostSettings::water: Option<WaterSettings>` (off by default).

- **CPU twin** (`engine_render::water`, no GPU types): `water_hit` (plane in front of the scene along the view ray), `water_normal` (three travelling waves; phase speed from the deep-water dispersion relation, so no speed setting), `refraction_offset_px`, `water_shade`: Schlick Fresnel (F0 0.02) between a reflection (sky gradient plus a sun glint, mirrored about the wave normal) and the refracted tap (scene colour times the transmittance `exp(-absorption * depth)` plus the deep colour times the rest), plus foam from the vertical depth at the pixel: a smoothstep over `foam_width_m`. A refracted tap that lies in front of the plane (a bank, a post) is replaced by the un-offset one.
- **GPU pass** (`water.wgsl`, `water.rs` in the backend): between `sky` and `fog-apply`. A pass cannot read and write one target, so the backend first copies `hdr-b` into a persistent copy and the fullscreen pass reads the copy with `textureLoad` (integer texels, so the taps equal the twin's), discards pixels that the plane does not cover and writes the rest. Frame graph: `water` reads depth and `hdr-b`, writes `hdr-b`; it runs only with the HDR chain.
- **Inputs from the app:** `camera_above_m`, `camera_xz`, `time_s`, and the reflected sky colours. Time is explicit (no clock in the render path), so frames reproduce and tests can compare.
- **Tests:** unit tests of the twin (hit, Fresnel, depth, foam, waves, front tap); `tests/water_gpu.rs` compares every pixel of a 64 x 64 frame with the twin (worst 0.9 of 255 on the hardware and the software adapters, limit 2) and checks pixels outside the water are bit-identical, and that off, under-water and out-of-range settings change nothing; `tests/gpu_water.rs` fills the meadow's pond (`docs/images/water-pond.png`, looked at): the water covers the pond only, is bluer than the dry basin, moves with time and has a foam rim. `water.wgsl` is in the parity table's `earlier` list; CI runs both tests.

## Not done

- **Planar or screen-space reflection of scene geometry:** the reflection is the sky gradient you pass, so trees and hills are not mirrored; the IBL environment is not sampled (the twin would need the whole octahedral lookup duplicated; a later phase can bind the IBL buffer).
- **Depth write:** the plane writes no depth, so fog, ambient occlusion, contact shadows and TAA treat the water as the bottom below it. Transparent draws (OIT) composite after the water, so they are drawn over it.
- A horizontal plane (+Y up) only; no flow (a river is a pond with a long shape), no waves breaking, no caustics, no underwater view (a camera below the plane draws no water), no sun shadows on the water, a single plane per frame, one 8-bit-free HDR copy of the frame per resize.
- A sky is not drawn by the post chain without an atmosphere (black), so water pictures look down. No river picture: the same plane serves, and the scenes of the next milestone choose their own.

## Consequences

The pass costs one full-frame copy and one fullscreen fragment pass while water is on, nothing otherwise. Apps must refresh the three per-frame fields; stale values show as a wrong plane height.
