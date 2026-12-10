# ADR-0048: GPU colour tiles reach the draw path at vertex rate

- Status: accepted
- Date: 2026-12-09
- Requirement/Phase: DRAW-01 to DRAW-04 / v1.6 Phase 33 (closes COL-04 of v1.5)
- Related: ADR-0046 (colour synthesis, tile arrays), ADR-0047 (promotion stage, vertex scatter), ADR-0035 (compute framework)

## Context

Phase 31 produced a synthesised 64x64 colour tile per patch and Phase 32 kept it resident but nothing drew it (v1.5 audit: COL-04 partial, no consumer, no mesh-level pair comparison). The lit fragment shader (`fs_color`) is hand-tuned, protected by goldens and has no tile binding, and changing it for a cosmetic opt-in path is out of proportion.

## Decision

**Vertex-rate consumer.** A generic kernel `vertex_pack_scatter.wgsl` (engine-render-wgpu, no planet types) writes the rgb bytes of the nearest tile texel of each grid vertex into one `Unorm8x4` vertex attribute and keeps the alpha byte and every other word. Mapping: texel `round(i (t - 1) / n)` per axis in integer arithmetic (`(2 i (t-1) + n) / (2 n)`), so the GPU is bit identical to its CPU twin `pack_scatter_cpu`. `ComputeHost::scatter_pack` has a refusing default, so fakes and the null backend keep the CPU colours. The planetary stage calls it after the colour batch's fence signalled, into the land colour (`ca`, vertex bytes 52 to 56) of cells whose mesh has the `PosNormalUvMorphColor` layout (dataset planets with a colour layer); other layouts count `colour_skipped`; a replaced buffer, failed fence, lost device, refused scatter or `ARC_GPU_CAPS=none` leave the CPU colour. Nothing waits on the GPU.

**What is written.** Only the land colour. The water colour (`cb`), the morph colours and the shoreline field (alpha of `ca` and `cb`) stay CPU, so geomorph handovers and shores are unchanged. The tile at a vertex is the CPU vertex colour plus the Phase 31 detail (noise, cover contrast, slope shedding, shore splat), so `fs_color` adds its own detail on top; the combined look is a few levels different from the CPU colour (reviewed: mean shift 2.7 to 3.3 over six frames of a dataset descent, no pixel over 24 levels, no seam), not equal to it.

**Tolerance.** Kernel against its CPU twin: exact words (test `stage_gpu`). Mesh level: every grid vertex colour of three real level-6 patches (3267 vertices) read back from the vertex buffer against `synth_tile` sampled by the twin: worst byte difference 0 on WARP and on the Intel Arc B580 (`gpu_colour_draw.rs`, limit 1 byte level, the Phase 31 tolerance); alpha and all other words unchanged.

**Not done (deferred).** Per-fragment sampling of the tile array (needs a tile binding in the planetary pass and a change to the golden-protected shader), the water and morph colours, procedural cells (no per-vertex land colour), hex (no tiling), skipping the CPU colour build (the CPU still builds and draws first). The path stays default off (`--gpu-gen colour`); no end-to-end win was measured (Phase 35 does that).

## Consequences

The Phase 31 tile has a real consumer and a mesh-level pair comparison, closing COL-04 at vertex rate. The generic pack-scatter is usable by any app that keeps a packed RGBA8 tile and draws a grid mesh.
