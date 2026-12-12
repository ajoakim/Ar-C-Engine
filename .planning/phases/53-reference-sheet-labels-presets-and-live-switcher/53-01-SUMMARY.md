# 53-01 Summary

`reference.sheet.ron` (3x3 of the nine scans, 1200x1200, `photo-rim`, name labels) renders on the CPU in about 1.5 s in release and on the GPU pass in about 35 ms (Intel Arc B580); WARP is bit-identical to the CPU (max 1 level). Presets (`studio`, `photo-rim`, `overcast`) replace the rig through existing fields, so the WGSL and params buffer are untouched; `labels: Off | Name | Source` draws a built-in 5x7 font after either renderer; `--preset`, `--labels`, `lab.preset`, `lab.labels` and the keys P and Enter switch them live (ADR-0067).

Measured: Intel Arc vs CPU at 1200x1200: max 29 levels, mean 0.006, 92 of 1.44 million pixels over 1 level, all at one-pixel discontinuities (silhouettes, sharp height steps). The reference scene's parity bound is 32 levels with the same mean bound; other scenes keep 2. Not a parallax or terminator-cutoff issue (both ruled out by experiment).

Visual result, still unlike a photograph: no mip maps (fine detail shimmers/aliases at this scale), no image-based lighting (no soft environment reflections, the dark side is black not softly filled), parallax is only 16 steps with no self-shadow and silhouettes stay perfectly round, scans are 512 px so close-ups are soft, the ACES curve clips the white plaster and gravel, and the font is a plain pixel font.

Tests: `tests/lab_reference.rs` (3), `lab_label` unit tests (2), `tests/lab_live.rs::viewer_switches_preset_and_labels`, `gpu_lab` reference parity (software and hardware) plus the CPU golden `tests/golden/cpu/reference.png`.
