# Phase 33: Colour tiles reach the draw path and Phase 30 process debt - Context

**Gathered:** 2026-12-09
**Status:** Ready for planning
**Mode:** Autonomous run (no user available); decisions from ROADMAP Phase 33, REQUIREMENTS DRAW-01..04 and PROC-01, v1.5-MILESTONE-AUDIT, ADR-0046 (colour synthesis, tile arrays), ADR-0047 (promotion stage, vertex scatter), `32-VERIFICATION.md`, `.claude/skills/project-conventions/SKILL.md`.

<domain>
## Phase Boundary

Close COL-04 (a draw-path consumer of the synthesised colour tile and a mesh-level CPU/GPU pair comparison) and the Phase 30 process debt (no VERIFICATION.md, one-line SUMMARY stubs). The lit fragment shader is hand-tuned and golden-protected, so the consumer is at vertex rate: the tile texel at each grid vertex is written into the land-colour attribute (`ca`, `Unorm8x4`, vertex bytes 52..56) of the drawn cell's vertex buffer on the GPU. The CPU colour stays the truth and is on screen until the fence signals. Per-fragment sampling is not attempted (deferred; recorded in the ADR and limitations).
</domain>

<decisions>
## Implementation Decisions

- **Generic kernel (DRAW-01).** `vertex_pack_scatter.wgsl` in `engine-render-wgpu` (no planet types): params count, grid edge cells `n`, tile edge `t`, tile word offset (one packed RGBA8 word per texel), destination stride and offset in words. Vertex `v` (row-major, `i = v % (n+1)`, `j = v / (n+1)`) reads the texel `(round(i (t-1) / n), round(j (t-1) / n))`, integer arithmetic only, and writes `(dst & 0xFF000000) | (src & 0x00FFFFFF)`: rgb replaced, alpha (the high byte of the shoreline field) kept. `ComputeHost::scatter_pack(key, index, dst, PackScatterSpec) -> Result` has a default that returns an error, so existing fakes and the null backend keep compiling and fall back. `CORE_KERNEL_PARITY` gets a row (exact words).
- **Promotion (DRAW-02).** In `gpu_stage::promote`, a colour batch scatter-packs tile `k` into `held[cell]` only when the vertex buffer is the one the job was prepared for and the layout is `PosNormalUvMorphColor` (word offset `52 / 4`); other layouts count `colour_skipped`; failure counts a fallback and never stalls. The land colour is the only attribute written (water colour `cb`, morph colours and the shoreline field stay CPU).
- **Pair comparison (DRAW-03).** Test in `planetary-app/tests/gpu_colour_draw.rs`: a real `PatchMesh` on a procedural terrain gives a `ColourTile`; the colour program runs through the non-blocking host (`submit`, fence polls), `scatter_pack` writes a vertex buffer of the colour layout seeded with sentinel words, the test reads it back (a tool read, outside the render path) and compares each grid vertex rgb with `pack_rgba8(synth_texel(...))` at the same texel within `GPU_COLOUR_PARITY`-derived tolerance (max 1 byte level expected), alpha and all non-ca words bit-identical to the seed. Skips on software, paravirtual and WARP adapters and when compute is missing.
- **Reviewed renders (DRAW-04).** A real-adapter descent with `--gpu-gen colour` on a dataset with colour (`target/earth/gebco-l5`, local, skips when absent) against the CPU run; images written to `target/phase33/` and viewed by the executor; pixel statistics asserted (few pixels over a threshold; the detail adds low-amplitude noise, so the bound is mean shift and seam steps, not equality). If the dataset is absent in an environment the test skips and says so.
- **Flags and fallback.** No new flag: `--gpu-gen colour` now also consumes. `ARC_GPU_CAPS=none`, no compute, flag off, failed fence, lost device give CPU colours (existing stage paths).
- **PROC-01.** Phase 30 `30-VERIFICATION.md` is written from ADR-0045, the tests named in the plans and later gates (cite only what exists); the five SUMMARY files are rewritten with what was built, files, numbers and deviations plus `requirements-completed` frontmatter. No claim beyond the evidence in ADR-0045 and the repository.
- **ADR-0048** records the vertex-rate consumer, the tolerance, the skipped layouts and what stays deferred.
- Conventions: files keep their line endings; no `Instant` outside telemetry/bench files; GPU tests skip on software/paravirtual/WARP; `docs/sdk-usage.md` names every flag/env var (no new ones; the `colour` entry text is updated).

### Claude's Discretion
Kernel workgroup size, counter names, test fixture sizes.
</decisions>

<deferred>
## Deferred Ideas
Per-fragment sampling of the tile array in the lit shader; writing the water colour and morph colours; hex tiling; dropping the CPU colour build.
</deferred>
