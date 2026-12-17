# ADR-0130: Light shafts

Status: accepted (v1.22)

## Context

The docs claimed shafts from the fog with shadows (anisotropic froxel scattering), but a dusk village shot showed none: the froxel fog is thin at the village's density and is skipped where compute is missing (WARP), so a low sun behind the castle gave a flat orange sky.

## Decision

- A radial screen-space pass, `light-shafts` (`shafts.wgsl`, `shafts.rs`, `PostSettings::shafts`, `LightShafts`), instead of extending the froxel fog: it works on every adapter, costs one pass, and reads the depth the frame already has. Froxel fog is unchanged.
- Each pixel marches 48 samples from itself towards the sun's screen position (`sun_pixel`, absent when the sun is behind the camera), a 4x4 Bayer offset, a sample on the sky (reverse-Z depth 0) is open; the result is the decay-weighted share of open samples, times a squared falloff to three quarters of the diagonal from the sun, times `intensity`, in the sun colour, added to the HDR image after the fog and the transparent resolve and before exposure and bloom.
- CPU twin `LightShafts::apply_image`; parity test in `engine-render-wgpu/src/shafts.rs` (2.4e-7 worst on hardware, exact on WARP, asserted at 1e-4); row `light_shafts` in `CORE_KERNEL_PARITY`; shared GPU test helpers in `test_util.rs`.
- The village: `--shafts <0..2>`, default 0; strength fades in over the first 3 degrees of elevation. `--sun 3 --azimuth 242 --shafts 0.8` on `aerial` shows rays fanning from behind the castle.

## Consequences

- See docs/limitations.md: sun in front only, sky-only openings, constant strength, no shadow-in-fog.
- At high strength the sky warms and washes out (1.5 looked heavy); 0.6 to 1 reads as dusk haze.
