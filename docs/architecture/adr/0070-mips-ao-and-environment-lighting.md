# ADR-0070: Mip filtering, the AO switch and procedural environment lighting

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: FID-01..04 / v1.10 Phase 55
- Related: ADR-0061, ADR-0062, ADR-0067, ADR-0068, ADR-0069

## Context

The reference sheet aliased on small spheres (2K maps sampled at the base level), the dark side was black, and reflections showed a two-colour sky. Both renderers must stay twins, the CPU twin avoids `powi`, `log2` and the other banned float ops, and the old goldens must not change.

## Decision

1. **Mips (FID-01).** `Sheet::filter` is `Bilinear` (default, the old behaviour byte for byte) or `Trilinear`. `lab_mips` builds each map's chain (2x2 box filter on 8-bit texels, clamped taps for odd sizes, down to 1 x 1); the albedo is averaged in linear light and re-encoded, the other maps are linear. Chains are built on the CPU (cached in `MaterialData::mips`), and the GPU receives the same bytes behind each base level, so generation cannot differ. The level comes from ray differentials: for every sample the rays one sample step to the right and down are intersected with the tangent plane of the hit (sphere, with the u wrap removed) or the plane of the hit triangle (mesh), giving `du/dx, dv/dx, du/dy, dv/dy`; `lod = 0.5 log2(max(|d/dx|^2, |d/dy|^2))` in texels of each map, clamped to the chain, blended between two bilinear fetches. A ray parallel to the plane gets a full-repeat footprint (coarsest level). `log2` is `log2_approx`: exponent from the float bits plus a degree-4 minimax polynomial of the mantissa (error 1.1e-4 in the level, identical on both sides). One footprint serves parallax, bump and every map. Measured (`mips_remove_the_aliasing_of_a_2k_map_on_a_small_sphere`): a 2048 x 2048 one-texel checker on a 96 px sphere differs from the mean-colour sphere by 71 levels RMS with bilinear and 0.0 with trilinear (sRGB-correct mips make the mean linear 0.5).
2. **AO (FID-02).** The occlusion map already multiplied the ambient light. `MaterialFile::use_ao` (default `true`) switches it off per material (`use_ao: false`). With an environment the map also occludes the specular part, through `spec_occlusion`: Lagarde's `(nv + ao)^k - 1 + ao` has `k = 2^(-16 rough - 1)` (0.5 at roughness 0, near 0 from 0.25), replaced by its two ends (`sqrt(nv + ao) - 1 + ao` and `ao`) blended over roughness 0 to 0.25: no `pow` or `exp2`.
3. **Environment (FID-03, FID-04).** `Sheet::environment` is `Off` (default: the sheet's two-colour sky, goldens unchanged), `Studio` or `Daylight`. An environment is a function of direction (three-colour vertical gradient plus up to four smoothstep-edged lobes), so no image file or licence is involved (a checked-in CC0 HDRI was judged unnecessary for a lab sphere). Diffuse: its irradiance as SH9 (`E(n)` by the Ramamoorthi and Hanrahan formula, `albedo * E / pi`). Specular: the function itself at roughness 0 and four prefiltered cubes (GGX lobe, `n = v = r`, weights `D(nh) nl dOmega` with `nh^2 = (1 + nl) / 2`; 32 texels per face edge at roughness 0.25, 16 at 0.5, 0.75 and 1), blended linearly in roughness (split-sum approximation: round lobe, no stretch at grazing angles, no horizon fade). BRDF term: the analytic Lazarov fit the lab already used. Everything is computed once per process from `+ - * /` and `sqrt` in f64 and passed to the GPU as numbers in the params buffer (the same data, so the shader only evaluates); `ambient` scales it, `sky` is unused while an environment is on. Flags: `--filter`, `--environment`, `lab.filter`, `lab.environment`, sheet fields `filter`, `environment`.
4. **GPU layout.** Material records grow from 32 to 40 words (each map: offset, width, height, mip levels; `use_ao`), the params header gains the filter flag (word 50) and the environment block offset (51), the per-cell coverage words (ADR-0068) move to word 56. Without `Trilinear` only base levels are packed, so memory is unchanged; with it the 54 maps of the nine scans take about 76 MiB of the 128 MiB texel binding.

## Parity and tests

CPU against GPU on WARP and the Intel Arc (`gpu_lab.rs`, `FIDELITY`: normal map, bump and parallax with mips, the studio environment, a mesh with mips and daylight, the reference sheet with both environments): at most 1 level, no pixel over 1, mean below 3e-4 (the common 2-level bound applies). `cpu_image_matches_the_shared_golden` is unchanged for the starter, relief and model sheets; the reference golden changed because the shipped sheet now turns both features on. At the shipped 1200 x 1200 size (ADR-0068's noise-floor test) WARP has one pixel at 36 levels and the Arc two pixels at up to 21, still the parallax branch flips of ADR-0068 (limit: 8 pixels over 2 levels, none over 64).

## Limits

- Trilinear, not anisotropic: a grazing footprint picks the coarse level of the long axis, so the limb of a sphere is softer than a hardware anisotropic filter would make it.
- The prefilter assumes a round lobe on the reflection vector (no stretching at grazing angles), the environment is low frequency (a 32 texel cube source for the convolution), and roughness is blended linearly between five levels; a sun lobe smaller than about 5 degrees would be undersampled.
- No shadowing of the environment (it lights every point from every direction except through the AO map), no horizon occlusion, no interreflection.
- Mip chains are cached per `MaterialData`; replacing a map afterwards keeps the old chain.
- The environment is procedural; loading an HDR image is not done.
