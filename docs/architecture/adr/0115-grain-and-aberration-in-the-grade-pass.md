# ADR-0115: Film grain and chromatic aberration in the grade pass

Status: accepted (Phase 105)

## Context

v1.19 asks for camera filters: depth of field, vignette, film grain, chromatic aberration and a filmic tone map. The vignette (`GradeSettings::vignette`) and the Hable filmic and other tone maps (`Tonemap`) have existed since Phase 27.

## Decision

Grain and chromatic aberration join the existing `grade` pass (`grade.wgsl`), which already reads the finished colour.

- Chromatic aberration samples red a fraction `chromatic` of the way out from the frame centre and blue the same fraction in, with four `textureLoad` taps and a hand-written bilinear blend (clamped edges); green stays put. It is skipped when 0, so an inactive grade stays bit-identical.
- Grain multiplies the colour by `1 + grain * n`. `n` is a triangular noise in [-1, 1) from a wrapping `u32` integer hash of the pixel and `grain_seed` (two 24-bit uniforms added), so the CPU and WGSL values are bit-identical; the application changes the seed per frame for moving grain.
- Order: aberration, LUT, vignette, grain.
- CPU twin `GradeSettings::apply_image` (with `grain_noise`, `grain_hash`); `finish_gpu.rs` compares a whole frame, channel by channel, for grain, aberration and all three effects, within the existing 3-level tolerance; the file already runs in the enforcing GPU CI step.
- The village sets filmic tone mapping, grain 0.05 and aberration 0.003 by default (`--tonemap`, `--grain`, `--aberration`).

## Not done

Depth of field. It needs the depth buffer in the finishing chain and a gather blur sized by the circle of confusion, a new pass with its own targets, not a few lines in the grade pass. A scene with a tilt-shift-free pinhole camera and the village's mostly mid-distance shots gain little from it; it is left for a milestone that has a use for it.
