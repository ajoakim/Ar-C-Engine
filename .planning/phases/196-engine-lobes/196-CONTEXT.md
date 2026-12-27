# Phase 196: the engine lit shader's lobes

Goal: bring `lit_textured.wgsl` (PBR branch) and its CPU twin `engine_render::pbr` to the BRDF correctness of the lab (ADR-0155): partial metals as a mix of a dielectric and a metal lobe, Kulla-Conty multiple scattering, the fitted ambient specular albedo, diffuse weighted by what the specular lobes took. CPU twin and WGSL together; planets unchanged (ADR-0156).
