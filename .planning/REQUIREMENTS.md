# Requirements: General-Purpose 3D Engine

**Defined:** 2026-12-07
**Milestone:** v1.5 GPU generation and streaming (SHIPPED 2026-12-08, archive: milestones/v1.5-REQUIREMENTS.md)
**Core Value:** The engine core must remain general-purpose and independent of any specialized capability (planetary rendering, physics, scripting, etc.); specialized implementations are validated through demanding reference applications but never become assumptions embedded in the core.

Scope rule for every requirement below: the CPU function stays the single source of truth for collision, gameplay, goldens and cache contents, and existing CPU goldens stay unchanged; a GPU result is cosmetic and must match its CPU twin inside a stated per-field tolerance (`Tolerance`/`compare_field`, ADR-0035), never entering a golden hash; generation and streaming stay asynchronous and render never waits on them (HLD 12.8), so GPU results are consumed a frame or more late by design and the CPU tile (or the coarser LOD) is shown until they arrive; GPU-facing types stay in `engine-render-wgpu` and `engine-render` stays GPU-type-free; planet-specific generation (detail layers, colour rules, tile layout, cube-sphere or hex lattice) lives only in the planetary extension crates, while generic helpers (tile decode, buffer and texture residency) enter the core compute framework only when they have no planet types; positions are reduced to camera-relative f32 on the CPU before dispatch (no f64 in WGSL); every GPU path is off by default until a recorded benchmark shows a win, has a CPU fallback (`ARC_GPU_CAPS=none` and missing compute give the all-CPU path) and every GPU test skips on software and paravirtual adapters instead of failing.

## v1.5 Requirements

### DEC: GPU-friendly tile decode (Phase 29, backlog 999.5 GC10)
- [x] **DEC-01**: An ADR defines a versioned, GPU-decodable tile payload (quantised heights with per-tile base and scale, optional delta coding, fixed block layout) as a new codec version beside the existing one, and old packs and caches still load unchanged
- [x] **DEC-02**: A generic compute decode kernel (quantised and delta height blocks to an `R32Float` or `R16Float` array layer or storage buffer) lives in the core compute framework with no planet types, with a CPU twin
- [x] **DEC-03**: The decode kernel matches its CPU twin within a stated tolerance table on the software adapter and on hardware (headless parity test), and encode then CPU-decode round trips within the quantisation step by a property test
- [x] **DEC-04**: The planetary dataset arm can write the new payload from existing baked tiles without changing the existing payload or its goldens, and a benchmark records tile bytes, CPU decode time and GPU decode time per tile versus the current codec
- [x] **DEC-05**: Where `TEXTURE_COMPRESSION_BC` or `_ASTC` is requested for colour payloads it is optional, negotiated in `caps`, and absent means the uncompressed path, shown in the capability lines

### RES: Generic residency and upload (Phase 29)
- [x] **RES-01**: A generic GPU residency helper in `engine-render-wgpu::compute` manages tile slots (texture-array layers or buffer ranges) with LRU eviction, an explicit byte budget and a per-frame upload cap, with no planet types
- [x] **RES-02**: Residency honours device limits (256 array layers per texture, storage buffer binding size) by spanning several arrays, and a test covers an over-limit request
- [x] **RES-03**: Slot lookup, eviction and budget logic are pure CPU code covered by unit and property tests (no slot reused while referenced, budget never exceeded)
- [x] **RES-04**: Each new kernel family gets its own timestamp pair by name (`dispatch:tile_decode` and the later kernels), with CPU timers and a visible notice when timestamps are unsupported (closes PROF-01 for kernels added in v1.5; RT-internal dispatches stay out of scope)

### TER: GPU terrain detail and normals (Phase 30, GC8)
- [x] **TER-01**: The planetary generator's local detail layers (the generator v3 relief and detail noise) are ported to a WGSL kernel in the planetary extension using the same integer hash and layer ids, evaluated in camera-relative f32
- [x] **TER-02** (positions and normals only; see ADR-0047): The kernel writes detail-added heights and height-derived normals (ADR-0020) for a batch of tiles into resident buffers that the existing terrain draw path can bind, with no readback on the render path
- [ ] **TER-03** (partial: morph targets and uv not produced by the GPU): A parity test compares the kernel to the existing CPU generator on the software adapter and on hardware with a per-field tolerance table (height metres, normal components, morph targets) documented next to the code
- [x] **TER-04**: Collision, `surface_radius_at`, cache contents and golden hashes keep using the CPU height function and are byte-identical before and after the phase (existing goldens unchanged)
- [x] **TER-05**: A benchmark records CPU versus GPU per-tile time for the procedural and dataset arms at the batch sizes in use, with a verdict recorded; the GPU generator is off by default unless the verdict is a win
- [x] **TER-06**: With compute unavailable, the flag off or a GPU dispatch failure, tiles are generated by the existing CPU path with no visible change and a notice in diagnostics

### COL: GPU colour-detail synthesis (Phase 31, GC9)
- [x] **COL-01**: A colour-synthesis kernel composes the colour detail layers (detail noise, splat or biome blending over the ADR-0021 colour sidecar) into per-tile colour output in the planetary extension, with the colour rules defined once in a shared spec so CPU and GPU cannot drift
- [x] **COL-02**: The kernel output matches the CPU colour path within a per-channel tolerance on the software adapter and on hardware, and the CPU colour output and cached sidecar bytes stay unchanged
- [x] **COL-03**: Output storage format is chosen per adapter (storage-texture format support is queried, buffer fallback otherwise) through the capability layer, and a test covers the fallback choice
- [ ] **COL-04** (partial: images viewed, seams and mean colour asserted; no mesh-level pair comparison, tiles not in the app draw path): Reviewed offscreen images of the same views with GPU and CPU colour show no seams at tile borders and no LOD detail-transition regression (ADR on blended detail transition still holds), viewed by the executor before the phase closes
- [x] **COL-05**: The generic part (a tile-array upload and sampling path for synthesised colour) is usable by the conventional scene through a documented core API, while the colour rules stay in the planetary extension

### STRM: Asynchronous integration and hitches (Phase 32)
- [x] **STRM-01**: GPU tile work is submitted from the streaming scheduler as budgeted batches that never block the frame: results are polled non-blocking, a tile is promoted to drawable only when its GPU result is ready, and the CPU tile or coarser LOD is shown until then
- [x] **STRM-02**: A frame-time guard test proves no code path on the render thread waits on a GPU result (no blocking poll or map-and-wait outside tests), and cancellation or a lost device falls back to CPU tiles without a stall
- [x] **STRM-03**: The scripted descent and replay harness reports hitch count (frames over 2x the median frame time) and tiles-to-detail latency for CPU-only, GPU decode, and GPU decode plus generation, cold cache and warm cache, recorded in a research note with the measured verdict on which paths ship on by default
- [x] **STRM-04**: Streaming memory stays within the declared residency budget during the descent (peak resident bytes reported), with eviction under pressure and no allocation spike on the render thread
- [x] **STRM-05**: Per-dispatch GPU timings for decode, detail and colour kernels appear in the diagnostics snapshot and the planetary overlay, and the upload cap and batch size are runtime settings with the defaults recorded
- [x] **STRM-06**: A flight example flag set (for example `--gpu-gen=decode,detail,colour`) enables each GPU path independently and the default invocation stays all-CPU unless STRM-03 shows a win

### PAR: Parity, fallback and gate (Phase 32)
- [x] **PAR-01**: One parity table lists every GPU kernel of the milestone with its CPU twin, tolerance per field and the adapters it ran on, kept next to `CULL_PARITY` and linked from the ADR
- [x] **PAR-02**: With `ARC_GPU_CAPS=none`, no compute or no timestamps, the example starts, flies the scripted descent and matches the all-CPU image-diff goldens
- [x] **PAR-03**: GPU tests skip with a clear message on CI software and paravirtual adapters and run on hardware; the CI configuration is checked so a skipped GPU test is never counted as a pass of the parity requirement (the hardware run is recorded in the phase verification)
- [x] **PAR-04**: An ADR records the milestone decisions: tile payload version, residency design, f32 camera-relative rule, tolerance policy, promotion-on-ready rule and what stays CPU-only (selection, set building, collision)

## Future Requirements

- Virtual texturing with page-table feedback (E4, backlog 999.11) and KTX2 or Basis transcoding (E2)
- GPU-resident vertex output drawn without a CPU copy for all tiles, if STRM-03 shows upload is the limit; pooled vertex and index buffers with multi-draw (16-04f)
- GPU simulation, skinning and spatial-query assist (backlog 999.6), GPU culling for planet patches
- Close GRAPH-02 transient pooling, AO-01, VOL-02 and the unconsumed sky-view table (v1.3 and v1.4 tech debt), per-archetype crater layouts (999.34)
- Dataset-arm bicubic sampling and border stencils on GPU beyond the first decode path, if the TER-05 verdict supports it

## Out of Scope

| Feature | Reason |
|---------|--------|
| Replacing the CPU generator or making GPU output authoritative | CPU is the truth for collision, gameplay and goldens (ADR-0035, Phase 16 spike) |
| GPU results in golden hashes or cache files | Float order differs across vendors |
| f64 in shaders or GPU-side f64 emulation | Core WGSL is f32 only; positions are reduced camera-relative on the CPU |
| GPU tree selection, LOD set building, streaming requests | Branchy, needs same-frame results; Phase 16 profile ranked it not GPU-able |
| Blocking readback on the render path | Violates HLD 12.8; readback is late and non-blocking or avoided |
| Virtual texturing, page-table feedback, KTX2 pipeline | Separate multi-phase effort (999.11, E2, E4) |
| New planet archetypes, dataset ingestion changes, changes to existing pack formats | Old payloads and goldens must load unchanged |
| Unrelated carry-over debt (AO-01, VOL-02, GRAPH-02, 999.34) | Not part of generation and streaming |
| ECS, physics, scripting, editor | Remain out of scope; ADR-0017 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| DEC-01 to DEC-05 | Phase 29 | Complete (DEC-05 negotiation only) |
| RES-01 to RES-04 | Phase 29 | Complete |
| TER-01, TER-04, TER-05, TER-06 | Phase 30 | Complete |
| TER-02 | Phase 30, 32 | Complete for positions and normals (scattered into the drawn vertex buffers in Phase 32) |
| TER-03 | Phase 30, 32 | Partial (morph targets and uv stay CPU-produced; see ADR-0047) |
| COL-01, COL-02, COL-03, COL-05 | Phase 31 | Complete |
| COL-04 | Phase 31 | Partial (viewed images only, no mesh-level pair comparison; see ADR-0046) |
| STRM-01 to STRM-06 | Phase 32 | Complete |
| PAR-01 to PAR-04 | Phase 32 | Complete |

**Coverage:** 30 requirements, all mapped to exactly one phase. Shipped 2026-12-08: 28 satisfied, 2 partial (TER-03, COL-04); see milestones/v1.5-MILESTONE-AUDIT.md.
