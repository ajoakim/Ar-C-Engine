# ADR-0096: In-scene text

Status: accepted (Phase 79, TXT-01..05)

## Context

The engine had no text outside the egui debug overlay and the lab's baked label bitmaps. Apps need numbers and names drawn in the scene (the pool power reading, contact-point names) without egui and without a font file.

## Decision

- `engine-render` owns a built-in 5x7 bitmap font (the table of the lab labels, extended with `% = > < ! [ ]`), glyph layout, a CPU rasteriser `rasterize_rgba8` and the label types `Label`, `LabelAnchor` (`Screen` pixels or `World(WorldPos)`), `LabelAlign`, `LabelSize` (integer pixel scale, or a world height in metres that picks the nearest integer scale up to a maximum). `layout_labels` projects labels with the frame's camera-relative maths and returns a `TextBatch` of quads. No GPU types.
- `RenderBackend::set_text(&TextBatch)` has a no-op default. `engine-render-wgpu` draws it in a new frame-graph pass `text` (after tone mapping and before the egui overlay, on the backbuffer): an R8 glyph atlas read with `textureLoad` and `discard`, no blending, integer scales only, so the GPU image equals `rasterize_rgba8` byte for byte. sRGB targets get the vertex colour decoded on the CPU.
- `engine-sdk`: `SceneState::labels` is filled by the app each frame and taken by the runtime.
- Pool window: percent and m/s over the power meter, and "n: BALL k" or "n: CUSHION" at the first contacts of the prediction; the number is the event index.

## Consequences

- CPU is truth: `crates/engine-render-wgpu/tests/text_gpu.rs` compares the GPU frame with the baseline plus the CPU raster on the hardware adapter and on WARP with `ARC_REQUIRE_ADAPTER=1`.
- A world-anchored label has no depth test (drawn over everything), no rotation and no anti-aliasing; text is ASCII upper case plus the listed symbols (lower case folds to upper).
- No new flag or env var.
