# 55-01 Summary

Mip chains with trilinear sampling from ray-differential footprints (`filter: Trilinear`), the `use_ao` per-material switch with a pow-free specular occlusion, and a procedural environment (`environment: Studio | Daylight`: SH9 irradiance, analytic roughness 0, four GGX-prefiltered cubes, Lazarov BRDF term) on both the CPU twin and the WGSL pass (ADR-0070). Defaults are `Bilinear` and `Off`, so the starter, relief and model goldens are unchanged; the shipped reference sheet turns both on.

Measured: a 2048 x 2048 one-texel checker on a 96 px sphere, error against the mean-colour sphere: 71 levels RMS bilinear, 0.0 trilinear. GPU against CPU (WARP and Intel Arc B580): every new variant (mips on normal/bump/parallax, studio on relief, mesh with mips and daylight, reference with both environments) at most 1 level, no pixel over 1, mean below 3e-4. Full-size reference: WARP one pixel at 36, Arc two pixels at up to 21 (parallax branch flips, ADR-0068 floor).

Images (inspected): `docs/images/material-sheet-reference.png` (trilinear + studio: the dark side keeps form with a soft fill, the wood shows softbox reflections), `material-sheet-reference-overcast.png`, and `material-sheet-reference-classic.png` (the Phase 53 look, `--filter bilinear --environment off`). Two tuning rounds: the first studio environment washed the contrast out (dark side as bright as 90 percent of the lit side); halving it kept form.

Still unlike photographic: no cast or contact shadows and no relief self-shadowing (Phase 56), a perfect sphere silhouette (no displacement), spherical UV stretch at the poles, no anisotropic filtering (soft limb), no subsurface scattering or clearcoat, a procedural low-frequency environment instead of a real HDRI (reflections are soft blobs), blown-out white plaster and gravel (no auto exposure or bloom), no lens effects.

Linux goldens were not regenerated (no Linux machine); the Linux per-OS GPU goldens cover bilinear scenes only and should hold; CI must confirm.
