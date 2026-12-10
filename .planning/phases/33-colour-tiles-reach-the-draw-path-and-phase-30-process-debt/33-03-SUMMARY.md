---
phase: 33
plan: 03
requirements-completed: [DRAW-02, DRAW-03, DRAW-04]
---

# 33-03 Summary

Colour promotion, pair comparison and render review.

- Stage: `gpu_stage::promote` writes a ready colour tile into the land colour (`ca`, bytes 52 to 56) of the held mesh when it has the colour layout (`colour_pack_spec`, unit-tested: tile offset, word offset 13, stride 24 words, `None` for other layouts); `StageReport` gained `colour_promoted` and `colour_skipped`; the fake-host colour test now asserts procedural meshes are skipped, not scattered.
- Mesh-level pair comparison (`planetary-app/tests/gpu_colour_draw.rs`): three real level-6 patches, colour kernel through the non-blocking host, pack-scatter into colour-layout vertex buffers seeded with distinct words, read back, compare each of 3267 grid vertices with `synth_tile` sampled by the twin: worst byte difference 0 on WARP and on the Arc B580 (limit 1), alpha and every other word untouched.
- Render review (`gpu_colour_draw_render.rs`, local dataset `target/earth/gebco-l5`, hardware only): descent on the cube topology, CPU against `--gpu-gen colour`, 228 colour tiles promoted, 0 skipped, 0 fallbacks; six frame pairs viewed (`target/phase33/colour_{cpu,gpu,diff_x8}_N.png`): mean colour shift 2.7 to 3.3 levels (0.0 on the first frame), no pixel over 24 levels, no seam or handover step beyond what the CPU image shows; the views are hazy and low contrast (the descent flies over ocean and cloud), so the review says little about fine detail. Skips without the dataset, on software or paravirtual adapters and without compute.

Deviation: the consumer is at vertex rate (per-fragment sampling would need a tile binding in the golden-protected lit shader); recorded in ADR-0048.
