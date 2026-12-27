# Plan 193-01 summary

- First render looked plausible; the numbers did not: a white metal in a white furnace came out 0.86 at roughness 0.25 and about 0.45 at 1.0. Four causes (the fourth, ambient diffuse added on top of the ambient specular, showed in a dielectric furnace test): Schlick-GGX geometry with `k = (r + 1)^2 / 8` (albedo 0.48 against 0.97 at `n.v` 0.3, roughness 0.25), no multiple scattering (0.31 of the light at roughness 1), and a Lazarov ambient albedo that is 14 percent low at roughness 0.25.
- Fixes (CPU and WGSL together): height-correlated Smith visibility as in the engine's lit shader; Kulla-Conty factor `1 + F0 (1 / (A + B) - 1)` on direct and ambient specular; `lab_dfg` degree 5 x 5 fit of `A` and `B` (worst error 0.017).
- After: furnace within 0.03 everywhere tested; matrix looked at (CPU and GPU): highlights shrink and brighten to a point, smooth metal is a near-dark body with two point highlights, rough metal lit not black, dielectric diffuse with a weak Fresnel highlight. GPU against CPU on the Arc B580: max 1 level, 0 pixels above 2, mean 1e-5.
- Goldens regenerated (CPU, Windows; Linux from CPU); contact sheet looked at.
