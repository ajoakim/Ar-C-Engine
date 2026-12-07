# Phase 31: GPU colour-detail synthesis - Context

**Gathered:** 2026-12-07
**Status:** Ready for planning
**Mode:** Autonomous run (no user available); decisions from ROADMAP Phase 31, REQUIREMENTS COL-01..05, backlog 999.5 (GC9), ADR-0020 (land-cover colour, palette), ADR-0021 (colour sidecar, `fs_color` fragment detail), ADR-0035 (compute framework), ADR-0044 (tile residency), ADR-0045 (program runner, resident outputs, what Phase 30 left for colour). Baselines are confirmed green before any edit (`engine-render-wgpu` `frame_baseline`, `compute_parity`, `tile_decode_gpu`, `program_gpu` with default caps and `frame_baseline` with `ARC_GPU_CAPS=none`; planetary-app `frame_baseline_planet`, `rocky_golden`, `desert_golden`, `dataset_goldens` with both; `cargo xtask check-deps`); the log is kept in the plan 31-01 summary.

<domain>
## Phase Boundary

A planetary-extension compute kernel that synthesises a per-tile colour texture (colour detail: multi-octave value noise on cover classes, slope shedding, shoreline splat between the land and the water colour of the ADR-0021 sidecar) from ONE shared rule spec that both the CPU twin and the WGSL consume, plus the generic tile-array upload and sampling path in the core compute and render framework with a per-adapter output format and a buffer fallback. The CPU colour path (`VertexColour`, the cell payload bytes, the palette, `fs_color`) is the source of truth and is not edited; goldens must not change. The GPU colour is cosmetic, off by default unless a benchmark says it wins, and every failure falls back to the CPU twin. Streaming wiring, promotion on ready and hitch measurement are Phase 32; engine core stays planet-independent and `engine-render` stays GPU-type-free.
</domain>

<decisions>
## Implementation Decisions

- **What is synthesised.** Per patch a `T x T` RGBA8 colour tile (T = 64, edge-aligned: texel centres lie on the patch border, so two neighbouring tiles agree exactly on their shared edge texels given the same shared vertex inputs; the sampling uv is `(u (T - 1) + 0.5) / T`). Inputs are CPU-prepared per grid vertex (`ColourVertex`, 3 x vec4 f32): land colour, water colour, shoreline field, relief character, slope, world-fixed noise position (draw origin mod 2^17 m plus local position, as ADR-0021 fragment detail). Texels are the bilinear blend of the four vertex inputs plus detail noise at the texel noise position. Dataset planets feed the real sidecar (`VertexColour`); procedural planets feed the palette colour of the vertex uv (water and land colour equal, no splat). `fs_color` stays the draw-time detail; the tile colour is an additional, optional, cosmetic texture and is not wired into the draw path of the app in this phase except in the review renders.
- **One shared rule spec (COL-01).** `planetary-core::gpu_colour::Rules` is a struct declared by one macro that also emits the field-name list; the spec values live once in `Rules::spec()`. The CPU twin reads the struct, the GPU reads the same values as an `array<f32>` storage buffer, and the WGSL index constants (`R_<FIELD>`) are generated from the same field list and prepended to the kernel source, so a rule cannot exist on one side only. The hash and the noise are integer (u32) so lattice values are bit-identical; only the float tail differs. No f64, no u64 in WGSL.
- **Rule content.** Octaves of 3D value noise on a 2^17 m lattice, weights and wavelengths from the spec, each octave cross-faded by `wavelength / texel size` (fully on above 6 texels, off below 1.5: the texel stand-in of the pixel-footprint rule in `fs_color`); cover weights from the colour itself (snow, sand, vegetation, rock), multiplier `1 + k n` with zero-mean `n`, zero-mean hue term, slope shed of snow and vegetation toward a rock tone, soft knee against clipping, gamma-2 light for mixing as ADR-0021 (sRGB bytes in and out), shoreline splat `smoothstep` of the field perturbed by noise with a small coastal band. Water texels carry little detail.
- **Output format (COL-03).** `GpuCapabilities.storage_rgba8` (device negotiates `Rgba8Unorm` write-only storage texture support through the adapter format features) and `engine_render::choose_tile_output(caps)` picks `TileOutput::StorageTexture` or `TileOutput::Buffer`; `ARC_GPU_CAPS=none` and `disable storage texture` policies give the buffer. Buffer output is packed `u32` RGBA8 words, always produced by the kernel entry `colour_buf`; the texture entry `colour_tex` writes the same synthesis with `textureStore`. A tile array texture is filled from the buffer by a copy, or directly by the texture entry. The choice and the fallback are covered by a test on a synthetic capability set and run on the real adapter.
- **Generic tile-array API (COL-05).** `engine-render` gets GPU-free `TileArrayDesc`, `TileOutput`, `choose_tile_output` and a CPU `TileArray` with bilinear `sample` (the CPU twin of the sampling WGSL). `engine-render-wgpu` gets `WgpuBackend::tile_array_create/upload/copy_from_resident/read/sample/release` plus the WGSL `tile_array_sample.wgsl` snippet; the conventional scene uses it with a generic checker kernel. Colour rules stay in `planetary-core::gpu_colour`; nothing in the core mentions planets.
- **Parity (COL-02).** `GPU_COLOUR_PARITY` per channel tolerance table (sRGB byte units, measured on WARP and on hardware). CPU colour bytes and sidecar bytes are asserted unchanged by the goldens (not edited) and by a test that the synthesis never mutates its inputs; the synthesis is a new function.
- **Flag and fallback.** `ARC_GPU_COLOUR=1` opts in (default decided by the benchmark verdict; off unless a win); `ARC_GPU_CAPS=none`, unsupported adapter or a failed dispatch yields the CPU twin and a visible notice string (`gpu colour: CPU fallback (reason)`), through `run_with_fallback`.
- **Viewing (COL-04).** A review test renders offscreen from orbit, limb and near surface for rocky, desert, ice and earthlike, in three variants (palette only, CPU synthesised tile, GPU synthesised tile) plus difference images, writes PNGs to `target/phase31/` and asserts no seam steps at tile borders; the executor views them.
- **CI lessons.** GPU tests skip on `capabilities().software` or a paravirtual name where hardware tolerance is asserted, use `let Some(..) = .. else { return; }`, never hard-code per-machine hashes, wait boundedly; shaders are WARP-safe (fixed-bound loops, scalar storage indexing, no dynamic vec4 indexing, no conditional texture taps). Files are CRLF where the repo is.
- **Docs.** ADR-0046, `docs/sdk-usage.md` (`ARC_GPU_COLOUR`, tile-array API), `docs/limitations.md`.

### Claude's Discretion
Octave counts and spec numbers, workgroup size, tile size constant, dump file names.
</decisions>

<code_context>
## Existing Code Insights
`planetary-core/src/heights.rs` (`VertexColour`, `colour_parts`), `terrain.rs` (`vertex_colour_lv`), `mesh.rs` (`build_patch_data`, uv), `gpu_detail.rs` (program plumbing, flag, report, fallback), `planetary-terrain/src/palette.rs` (palettes), `crates/engine-render{,-wgpu}/src/program.rs`, `compute.rs` (`Kernel`), `caps.rs`, ADR-0021 `fs_color` (`lit_textured.wgsl`), Phase 30 `tests/gpu_detail_review.rs` and `support/review_view.rs`.
</code_context>

<specifics>
## Specific Ideas
Seam check on shared tile edges; colour detail cross-fade over LOD distance (no pop); difference image and per-channel histogram.
</specifics>

<deferred>
## Deferred Ideas
Binding tile textures into the app's draw path and streaming promotion (Phase 32); virtual texturing page tables; BC/ASTC transcoding; mipmaps of tile arrays; GPU-side splat of more than two sidecar layers.
</deferred>
