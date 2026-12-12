# Phase 52: CC0 texture import tool and starter set - Context

**Gathered:** 2026-12-12
**Status:** Planned
**Mode:** Autonomous run; ROADMAP Phase 52, REQUIREMENTS TEX-01..05, ADR-0060 (material files).

<domain>
## Phase Boundary
`conventional-3d` (`material_import.rs`, `material_file.rs` source sidecar, example `import_material`), `assets/materials`, ADR-0066, docs. No new dependency (the importer takes an unpacked folder, so no zip crate), no planetary code.
</domain>

<decisions>
- Import tool is a library module plus a thin example, like `gen_materials`; input is an extracted pack folder (`unzip` stays a documented shell step).
- Pack mapping: Color -> albedo (sRGB), NormalGL -> normal (NormalDX only as a fallback, green flipped), Roughness, AmbientOcclusion, Displacement -> height, Metalness -> metallic. Scalar maps keep the red channel. 16-bit input is converted to 8 bit (`decode_image` accepts 8 bit only).
- Size policy: per-map dimension cap (default 2048), total decoded-memory cap (default 128 MiB as RGBA8), optional `--size` downscale (Lanczos). Checked-in set is 512 px: nine materials at 1K need about 189 MB in the GPU texel binding (limit 128 MiB, one u32 per texel) and the repository budget is about 25 MB; with no mips (Phase 55) 1K only adds aliasing on a 500 px sphere.
- Sidecar `source.ron` in every material folder (source URL, licence, credit, pack id); a test requires it. The six procedural starter folders get one too (licence MIT OR Apache-2.0).
- Real materials get distinct names (`rock030`, `bricks059`, ...); the procedural starter set and its goldens stay.
</decisions>

<deferred>
2K/4K GPU path (per-material binding split or scalar packing); JPEG storage in the loader; zip reading in the tool.
</deferred>
