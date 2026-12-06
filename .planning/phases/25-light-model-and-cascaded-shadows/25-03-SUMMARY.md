# 25-03 Summary: lights in the shader and the cascaded shadow pass

Done: lit shader sums point and spot lights (parity with the CPU twin, worst diff 0.51/255), a
`shadow-cascades` graph pass renders one depth-only pass per cascade (plain, morph, morph-colour and
instanced casters), the lit shader samples it with 3x3 PCF, normal-offset and slope-scaled depth
bias and a cascade blend. The deferred (atmosphere) path scales the albedo, an approximation.

Evidence: frame_baseline hashes unchanged with shadows off (bit-identical); flat ground shows 0
differing channels at steep and grazing sun (no acne); `gpu_shadows.rs` checks shadows behind a
10 cm prop, a 1 m cube, a 40 m tower, an instanced cube and an 80 m wall; cascade crossing has no
seam. PNGs viewed: far_on, far_off, cascades_tint (each cascade a colour, shadow continuous across
the split), near_on (soft PCF edge, no peter-panning gap).
