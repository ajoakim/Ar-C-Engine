# ADR-0129: Screen-space reflections

Status: accepted (v1.22)

## Context

PBR surfaces reflected only the sky probe (ADR-0101), so wet cobbles, glass and polished stone showed the same blurred sky whatever stood in front of them: a lit house across a wet street did not appear in the street. The lit pass keeps no per-pixel normal or roughness for a post pass (its second target is zero for lit surfaces).

## Decision

- The lit pass writes, for every PBR pixel, the shading normal and a negative code of (perceptual roughness, Fresnel weight) in the G-buffer's fourth channel (`engine_render::pack_surface`: five bits each, weight on a square-root scale, exact in f16). Negative, because every existing consumer (sky composite, ray traced shadows and their denoiser) tests `w > 0.5` for "surface the composite lights"; with the sign none of them changes and no golden moves with the pass off. Non-PBR pixels keep 0.
- The pass `ssr` (`ssr.wgsl`, `ssr.rs`, `PostSettings::ssr`, `ScreenSpaceReflections`) runs on `hdr-b` after the sky and before the water and the fog, so reflections are fogged, exposed and bloomed with the rest. It copies the colour (as the water pass does), marches the mirror ray of each coded pixel in screen space and writes back `colour + intensity * fade(roughness) * weight * confidence * (hit - probe(R, roughness))`. The probe term is the one the lit pass already added, so a hit replaces it instead of adding to it; a miss, a ray that leaves the screen, a sky hit or a surface rougher than `max_roughness` keeps the probe (the fallback). The pass needs the image-based lighting environment (it evaluates the same probe) and is skipped without it.
- The march is a fixed budget: the first sample 1.5 px along the projected ray (a grazing ray stays inside its own pixel for less), then at most 48 evenly spaced samples (4 px or more apart), depth compared as reciprocal view depth (linear in screen space), a 4x4 Bayer offset, a five-step bisection of the first front-to-behind crossing. A crossing counts only within a thickness (`thickness_m` plus 2 percent of the sample's depth), so a ray that passes behind a nearer object at a depth jump does not hit it. Confidence fades towards the screen edge and the end of the ray.
- CPU twin `ScreenSpaceReflections::apply_image`; parity test in `engine-render-wgpu/src/ssr.rs` on synthetic colour, depth and G-buffer arrays (the depth reaches the GPU through a `frag_depth` pass because `Depth32Float` cannot be a copy destination): 1.6e-7 worst on hardware and WARP, asserted at 1e-4. Row `screen_space_reflections` in `CORE_KERNEL_PARITY`.
- The village: `--ssr <0..1>` (the strength).

## Consequences

- Only what is on screen reflects: a building behind the camera, an object hidden by a nearer one and anything off the edge fall back to the sky probe. Near the screen edge the reflection fades to the probe, so it never ends in a hard line.
- One sharp mirror ray per pixel, so there is no glossy blur of the reflection itself: a rough surface fades to the probe instead (`max_roughness`, default 0.55, fully faded above it). Wet paving (roughness about 0.28) reflects; dry paving does not.
- The Fresnel weight is a scalar (luminance of F times occlusion), so a tinted metal reflects the scene untinted; its probe term, which is tinted, is replaced by an untinted one.
- Water does not take part: the water pass draws after this one and has its own sky reflection (a planar scene reflection for water is not done). Transparent (OIT) surfaces do not write the code.
- Cost: one full-screen copy of the HDR image and one pass of at most 48 depth reads per reflective pixel.
