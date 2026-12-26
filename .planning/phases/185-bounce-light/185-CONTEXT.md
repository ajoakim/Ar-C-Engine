# Phase 185: bounce light

v1.38 replaced nothing: the only bounce was one warm term in the environment's ground. Goal: a coarse irradiance volume computed from albedo times sun on the surfaces the rays hit, sampled in the lit shader, with a CPU twin and a GPU parity test. ADR-0151 reasoned that the probe volume could not do it (sky occlusion only, 4096 cap, replaces the IBL diffuse, clamps at the edge); this phase fixes each of those.
