# ADR-0164: Three GPU parity failures on the AMD rig (RX 6700 XT, RADV, Mesa 25.2.8) and their causes

Status: in progress (item 1 done)

## Context

Three GPU tests passed on the Intel Arc B580 (Vulkan, Windows) and on every CI adapter (WARP, lavapipe, macOS) and failed on the AMD rig: the depth-of-field parity test, the lab parity tests on the `model` scene, and a planetary software-adapter fence. They are real cross-vendor bugs, so each was root-caused, not skipped or loosened. Method: reproduce on the rig, read the GPU image against the CPU one at the failing pixels, and change one thing at a time.

## Decisions

1. **Depth of field read the depth one texel up and left (fixed).** Test: `finish_gpu::depth_of_field_matches_its_reference...`, worst channel delta 92 at (16, 6) where the CPU expects black. A column and a row scan of the GPU depth texture (the shader temporarily returned the sampled depth as colour) against the plain colour image showed the quad edges at 11 and 86 in the depth against 10 and 85 in the colour: exactly one texel of shift, in x and y, over the whole frame (1563 of 9216 pixels differed). Cause: `depth_at` mapped a frame texel to a depth texel with `vec2<i32>(vec2<f32>(q) * vec2<f32>(dd) / vec2<f32>(sd))`. With `dd == sd` this is `q * 96 / 96`; the WGSL division is allowed 2.5 ulp and RADV computes it as a multiply by a reciprocal, which lands one ulp below the integer, and the conversion to `i32` truncates to `q - 1`. Intel, WARP and lavapipe divide exactly. It is a shader bug (an integer mapping done in floating point), not a driver bug. Fix: `let r = q * dd / sd;` in integer arithmetic (exact, and the same nearest-texel rule for an upscaled frame). The CPU twin needs no change (it takes a same-size depth image). Verified: all 8 `finish_gpu` tests pass on the rig (RADV) and on the Intel Arc locally. DoF is off in the planets (no `DepthOfField` in their post settings), and the shader has no other float-to-index division (`grade.wgsl`, `post.wgsl` use `textureDimensions` only for scale factors, not texel indices).
