# Phase 123: parallax occlusion mapping

Height rides in the orm alpha; `PbrMaterialDesc::parallax` (uv units) turns the 16-layer march of `lit_textured.wgsl` on; CPU twin `engine_render::parallax_uv`; GPU parity in `pbr_gpu`; village `--pom <0..4>` (default 1) on paving, rough stone and ashlar from the photo sets' height maps. ADR-0131.
