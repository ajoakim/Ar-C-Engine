# 27-05 Summary: Temporal upscaler

Requirements: TAA-03

`render_size()` split (depth, HDR chain, AO, OIT, instancing, velocity internal; taa, grade, overlay display), jitter-aware new-sample weight, history reset on scale change; error vs 4x reference at 0.5: 0.0087 vs 0.0139 plain stretch, at 0.7: 0.0069 vs 0.0087.

Commit: feat(27): temporal upscaler at render scales 0.5 to 1.0 with a render-size split and jitter-aware history weighting (TAA-03)
