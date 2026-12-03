# Phase 12: LOD Detail Transition - Research

**Researched:** 2026-12-03
**Domain:** terrain LOD appearance handover (wgpu vertex morph, Rust)
**Confidence:** MEDIUM. The code facts are read from source and tagged VERIFIED. Which pop term dominates is a hypothesis until Wave 0 measures it, tagged ASSUMED.

<user_constraints>
## User Constraints (from CONTEXT.md)

### Locked Decisions
None. All implementation choices are at Claude's discretion.

### Claude's Discretion
All implementation choices. Starting points: ROADMAP goal and success criteria, ADR-0014, the existing vertex colour geomorph (colour A/B with morph targets, plans 14-03/14-05 in `lit_textured.wgsl`) and the Phase 11 v3 generator. Human-flight confirmation (criterion 1) is a user checkpoint: do not claim it without their verdict. Render and inspect frames offscreen first (`planetary-app/tests/orbit_review.rs` pose renderer).
Known Phase 11 inputs: v3 is the default; v3 streaming converges in 25 frames vs the v2-tuned bound 20 (tests pinned to v2). Terrain mesh reach (~18 km at 216 m altitude vs ~52 km horizon) is a separate follow-up.

### Deferred Ideas (OUT OF SCOPE)
Terrain reach vs horizon; orbit-scale range-aligned mountains; v3 streaming bound retune.
</user_constraints>

<phase_requirements>
## Phase Requirements

| ID | Description | Research Support |
|----|-------------|------------------|
| VIS-01 | colour and detail blend across level change | Section "Where the pop comes from": extend the blend to the attributes that are not morphed today |
| VIS-02 | blend driven by the geomorph factor | Reuse `draw.params.x` (`RenderItem::with_morph`), no new factor |
| VIS-03 | scripted descent test, v1.0 baseline fails | Section "Metric and test design" |
| VIS-04 | no sync waits, no cracks, coarse fallback blends | Pitfalls 1, 2, 4 |
| VIS-05 | generic render API only | New vertex attributes are "second normal" and "second surface word" in `engine-render` |
| VIS-06 | ADR 0031 extends ADR-0014 | Section "ADR" |
</phase_requirements>

## Summary

Vertex position, uv, colour A/B and shoreline selector are already morphed by the same factor (`vs_morph_color`, `lit_textured.wgsl:98-115`; `draw.params.x`). Fragment detail fades by pixel footprint (`dfade = 1 - smoothstep(2.5, 45, px)`, `color_core` line 207). That fade is a pure function of the screen-space metres per pixel and the world-fixed anchor. It does not depend on the level, so it cannot pop at a level swap. [VERIFIED: shader read]

Three per-vertex inputs to the fragment shader are NOT morphed, so they step when a child replaces its parent (even at morph = 1, where positions and colours already equal the parent's):
1. **Normal** (`o.nrm = draw.normal * i.nrm`, line 103). The v3 normal comes from a stencil at the level's own grid step (`border_normal_at` -> `border_normal_step_lv`, `planetary-core/src/mesh.rs:222`). The child normal is sharper than the parent's, so the lit relief changes in one frame. ADR-0014 decision 6 documents this as a "small" limitation; Phase 11 made relief normals the main look, so it is no longer small. [VERIFIED: code; magnitude ASSUMED until measured]
2. **`aux.x` rough** (`VertexColour.rough` = `local_rough(d, k, ..)`, `heights.rs:766`), per level k, and **`aux.y` slope** (computed in `uploader.rs:upload_colour` from the unmorphed normal). Both scale the detail amplitude (`amp * (0.3 + 1.0 * rough)`, `steep`, `bump`) and rock exposure. A level swap steps detail contrast and rock/snow shedding: this is the "sharpen" in blur-then-sharpen. [VERIFIED: code; magnitude ASSUMED]
3. **Colour beyond the colour data** (`vertex_colour`, `heights.rs:752`): when `k > top` the morph colour equals the own colour, so there is no colour blend there. That is fine for colour (no data difference) but the normal and rough still change.

Coarse fallback: `effective_cut` draws the nearest resident ancestor. When the child arrives, `gpu_frame` (`system.rs:1455-1482`) shows it at exactly 1.0 (first-frame guard, parent in `prev_drawn`), then slews down by `1 / morph_frames` (8 frames). That blends geometry and colour from the parent. It does NOT cover multi-level jumps (a grandparent drawn, the child appears): the child at m = 1 shows the parent-level surface, not the grandparent's, so a step of up to one level remains. ADR-0014 already counts these (`multi_level_handovers`, `morph_handover.rs`). Requests go ancestors-first (`requests.rs`), so these arise from trims, eviction, fast flight and initial stream-in only. [VERIFIED]

**Primary recommendation:** Keep factor `m` unchanged. Add a morph normal and a morph surface word (rough, slope) to the generic colour-morph vertex layout, blend them in `vs_morph_color` with the same `t`, and prove it with a CPU handover-delta metric plus an ignored GPU image series. Do not add a second pass, cross-fade or texture.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary | Rationale |
|------------|-------------|-----------|-----------|
| Blend factor per draw | planetary-terrain `gpu_frame` (extension) | engine-render `RenderItem::morph` | Factor already computed there; the generic API only carries a float |
| Second normal / second surface word | engine-render vertex layout (generic) | planetary-core payload (supplies values) | Named "morph_normal", "morph_surface"; no planetary words (VIS-05) |
| Blending in shader | `lit_textured.wgsl` `vs_morph_color` | - | Same `t` as position and colour |
| Payload encode/decode | planetary-core `cell_payload.rs` (v8) | planetary-terrain `uploader.rs` | Worker thread builds, main thread uploads; no sync wait |
| Metric / test | planetary-app tests | engine-render-wgpu (readback) | Test-only |

## Standard Stack

No new crates. wgpu 30, glam, bytemuck, `image` (already in tree) are enough. `png` write exists in `orbit_review.rs::write_png`. [VERIFIED: tree]

## Architecture Patterns

### Data flow (one frame)
```
camera -> TerrainSystem::gpu_frame (system.rs ~1455)
   per drawn leaf: m_dist = morph_factor(d, d_start, d_end); shown m = first-frame guard (1.0) | slew max(m_dist, prev - 1/8)
   -> RenderItem.with_morph(m)  -> draw.params.x
vertex: pos/uv/colourA/B/sel/[NEW normal, rough, slope] = mix(own, morph_target, t)
fragment: detail fades by px (unchanged) using blended rough/slope/normal
```
Worker side: `build_mesh` (cube/hex) -> `CellMesh {vertices, morph, colours}` -> `cell_payload` encode -> main thread `uploader.rs::upload_colour` -> `create_lit_morph_color_vertices`. No wait is added: the new targets are computed in the same worker job.

### Pattern: extend the morph layout (VIS-05)
`VertexPosNormalUvMorphColor` (`engine-render/src/backend.rs:166`, 84 bytes, shader locations 0-10). Add `morph_normal: [i8;4]` (snorm, or oct-packed) and `morph_surface: [u8;4]` -> +8 bytes, locations 11 and 12 (well under the 16 attribute limit). Update `encode_lit_morph_color_vertices`, `pipeline.rs` layout in engine-render-wgpu and the doc-comment on `VertexLayout::PosNormalUvMorphColor`. Alternative with no layout growth: compute rough and slope from the interpolated morphed position in the fragment shader. Rejected, because derivatives of the blended surface cost more and slope needs the normal anyway.
Normal target definition: the parent-level normal at the same direction, `border_normal_at(terrain, level - 1, dir, angle0)` (face-independent, so same-level neighbours agree on the border and seams cannot open). The code that does this for the v2 ramp is `uv_at_level` (`mesh.rs:573`); copy its pattern. Rough target: `local_rough(d, k - 1, ..)` exactly like `morph_land` uses `colour_parts(d, k - 1)`. Slope target: computed from the target normal in the uploader.

Payload: bump to `CELL_PAYLOAD_VERSION_V8` (V7 is current, `cell_payload.rs:29`), `CELL_VERTEX_BYTES_V8 = V7 + 8`. Keep older decoders and goldens as the existing V5-V7 code does. The mesh golden for v3 changes, so regenerate with the user-approved process used in Phase 11 (do not silently rebless).

### Anti-patterns
- A second factor or a per-level time constant for appearance: VIS-02 requires the same factor.
- Cross-fade or dither of two meshes (ADR-0014 rejected: overdraw, noise).
- Morphing normals toward the ancestor on multi-level jumps: single target only; keep counting them.
- Changing the selector, `morph_end_scale` or `morph_frames` to hide pops: they are tuned by ADR-0014 tests.

## Don't Hand-Roll

| Problem | Use instead |
|---------|-------------|
| Blend factor | existing `morph_factor`, `RenderItem::with_morph` |
| Image diff / PNG | `engine-render-wgpu/tests/image_diff.rs` helpers, `orbit_review.rs::write_png`, `read_offscreen_rgba8` |
| Descent script | `DescentScript` (`planetary-app/src/descent.rs`), `set_pose_override` |
| Level-change event detection | `TerrainReport` fields `morph_first_frame_defects`, `handover_gap_max`, `multi_level_handovers`, churn refine/coarsen events (`planetary-terrain/src/churn.rs`) |

## Metric and test design (VIS-03)

Two layers. Layer A is CI-safe, deterministic and needs no GPU. Layer B is image-based and ignored by default.

**A. CPU appearance-delta at handover** (new test in `planetary-app/tests`, structured like `morph_handover.rs`: `run_script`, `Frame`, `Ctx::delta_max`). For every refine event (child first shown, from the existing event detection) compute, over the child's vertices, the value the shader would produce at the shown `m` minus the same quantity of the parent-level surface at the same direction:
- `dC` = max over vertices of |linear RGB(own blended) - linear RGB(parent colour at dir)|, from `mesh.colours` own/morph arrays; blended = mix(own, morph, m).
- `dN` = max angle between blended normal and parent normal.
- `dR` = max |rough_blended - rough_parent| (and slope).
Frame metric `P(f) = m_shown * max(dC/Cref, dN/Nref, dR)` is the step at the event frame; the continuous term (m changes slew-limited) is bounded by the existing slew. Assert `P <= T` with T stated in the test and ADR. Baseline: the same function with the normal and rough NOT blended (that is the v1.0 behaviour; implement via a `blend_appearance: bool` test knob in the metric, not in shipped code) must exceed T on the v3 descent. Calibrate T = 0.25 x baseline max and require an absolute floor documented in the ADR. [ASSUMED numbers; calibrate in Wave 0]

**B. GPU frame series** (`#[ignore]`, same env style as `orbit_review.rs`; procedural planet `ARC_ORBIT_PROC` so no pack is needed, `settle_each_frame = true`). Slow approach, 0.5 % altitude per frame (as `morph_handover::slow_approach`), 1280x720, terrain-only (`post=false`, no clouds). Per frame: mean linear luminance L, mean RGB, and sharpness S = mean |Laplacian| of luminance over non-sky pixels. Pop score = |second difference| of each series, max over frames flagged by a refine event divided by the 95th percentile over unflagged frames. Threshold example: ratio <= 2.0. This is robust to camera motion because the slow-approach background drift is smooth; only a one-frame step produces a large second difference. [ASSUMED threshold]

Other test facts:
- Tests `morph_handover`, `streaming_lag`, `reselect_equality` are pinned to `TerrainParams::demo_v2()` (`morph_handover.rs:39`). New tests must run on v3 (default, `AppSettings::set_generator(3)`); do not unpin the old ones (deferred retune).
- Existing `flicker.rs::colour_class_pop_fraction_by_level` already quantifies palette-class change per level for v1/v2 sampling; reuse its idea but it is a diagnostics print, not an assert.
- The descent bench (`planetary-app/benches/stream.rs`, criterion) must not regress: +8 bytes per vertex raises the byte budgets; re-run and compare (Phase 11 bound: hex descent p95 <= 4.19 ms vs 8 ms).

## Common Pitfalls

1. **Border cracks / seams.** Normal and rough targets must be face-independent and identical for same-level neighbours (use `border_normal_at`, never a per-patch interior stencil on the border ring). Add a seam test like `hex_seam.rs` for the new fields (equal targets across same-level borders).
2. **First-frame step.** At m = 1 the child must equal the parent exactly in the new fields too. Test: child morph normal equals parent's own normal at the shared directions within f32/snorm quantisation; quantise the same way on both sides or the step reappears (pitfall for snorm8 normals: 1/127 is about 0.45 degrees, check against the bound).
3. **Bit-exact golden churn.** The mesh/payload goldens (`v3_mesh_golden`, hex golden) change; ADR-0008 exact-op rule applies to heights only, but keep new fields out of terrain hashes (as ADR-0014 decision 8).
4. **Coarse fallback and sync waits.** Targets are built in the worker job. Never compute them lazily on the main thread (`production_path_never_blocks_for` test in `descent.rs` guards this).
5. **Water/shore.** `sel` morphs already; do not blend `rough` over water (it is 0 there) and keep the shore threshold on the blended `sel`.
6. **Hidden planet words in the generic API.** Field names must be "morph_normal"/"morph_surface"; the shader comments must not say planet or terrain-only logic. `engine-core`/`engine-render` must stay free of planetary types (`sdk_only.rs` test).
7. **Software adapter.** The shader avoids dynamic loops over arrays in places ("Unrolled (software adapters)"); keep the new code branch-free and unrolled.
8. **Do not claim visual success.** Render pose images (before/after) via `orbit_review` with `ARC_ORBIT_ALT` at 20 km, 2 km, 300 m, inspect them, and leave the flight verdict to the user.

## Code Example (shader change, sketch)

```wgsl
// vs_morph_color: blend the normal and surface word with the same t as position and colour.
o.nrm = normalize(draw.normal * mix(i.nrm, i.mnrm, t));
o.aux = vec4<f32>(mix(i.aux.xy, i.maux.xy, t), i.aux.zw);   // rough, slope; detail strength and drift unchanged
```
Note `aux.z` (detail strength, 0 disables) and `aux.w` (drift) are level independent and stay as they are.

## ADR (VIS-06)

New `docs/architecture/adr/0031-appearance-morph.md` (next free number; 0030 is the last), status accepted, "Extends ADR-0014". Record: the pop terms found (normal, rough, slope, multi-level jump), the measurement before/after from layer A and B with the numbers, the chosen technique (second normal and surface word, same `m`), cost (+8 B per vertex, payload v8, bench numbers), rejected options (cross-fade, second pass, per-level fade), and limits (multi-level jumps counted; human flight pending). Add a one-line pointer in ADR-0014 "Known limits" and update `docs/architecture/adr/README.md`.

## Assumptions Log

| # | Claim | Risk if wrong |
|---|-------|---------------|
| A1 | Unmorphed normal/rough/slope are the dominant remaining pop | Wave 0 measurement may show another term (for example colour at `k > top`); plan a first measure-only task before shader work |
| A2 | +8 B/vertex is acceptable | Budget tests (`descent.rs` caps, residency byte budget) may need updates |
| A3 | Thresholds (T, ratio <= 2.0) | Calibrate from the baseline run; record in ADR |
| A4 | snorm8 normal quantisation is below visible and below the metric bound | Use oct-pack 16 bit or f16 x2 instead |

## Open Questions

1. Is the multi-level handover frequent enough in a normal flight to need a stronger answer? Count with `multi_level_handovers` on the v3 descent (Wave 0). Recommendation: leave counted, document.
2. Can the user flight be done on the dataset pack only? `orbit_review` needs `target/earth/gebco-l6s` (present locally). Procedural is enough for the CI-style test.

## Environment Availability

| Dependency | Available | Note |
|------------|-----------|------|
| Rust toolchain | assumed present (project builds); not re-probed | pinned in `rust-toolchain.toml` |
| GPU adapter | needed for layer B and PNG review; tests with `#[ignore]` | software adapter fallback `ARC_ORBIT_SOFTWARE=1` |
| Earth pack `target/earth/gebco-l6s` | present locally | only for dataset review renders |

## Validation Architecture

| Property | Value |
|----------|-------|
| Framework | cargo test (nextest optional), proptest, criterion |
| Quick run | `cargo test -p planetary-app --test morph_handover` (existing), new `--test appearance_handover` |
| Full suite | `cargo test --workspace` |

| Req | Behaviour | Type | File |
|-----|-----------|------|------|
| VIS-01/02 | blended normal/rough/colour equals parent at m = 1, own at m = 0 | unit | planetary-core tests (Wave 0 new) |
| VIS-03 | handover delta <= T on v3 descent; baseline > T | integration | `planetary-app/tests/appearance_handover.rs` (new) |
| VIS-03 | GPU series pop ratio | ignored GPU | same file, `#[ignore]` |
| VIS-04 | seam equality, no blocking, fallback event delta | integration | `hex_seam.rs` extension, `descent.rs` |
| VIS-05 | no planetary words in engine-render | existing | `sdk_only.rs`, grep in review |
| VIS-06 | ADR exists | review | docs |

Wave 0 gaps: the `appearance_handover.rs` metric and its baseline run; payload v8 round-trip test; regenerated goldens.

## Security Domain

Not applicable (no input from outside the process, no network, no auth). The one trust boundary is the payload decoder: v8 must keep the exact-length and finiteness checks of v4-v7 (reject malformed input).

## Sources

- Primary (VERIFIED, read in this session): `crates/engine-render-wgpu/src/shaders/lit_textured.wgsl`; `crates/engine-render/src/backend.rs` (vertex struct); `extensions/planetary/planetary-terrain/src/system.rs` (`gpu_frame`), `uploader.rs`; `planetary-core/src/heights.rs` (`vertex_colour`, `local_rough`), `mesh.rs` (normals, `uv_at_level`), `lod/select.rs` (`morph_factor`, `refine_distance`), `cell_payload.rs` (versions); `planetary-app/tests/{orbit_review,morph_handover,flicker,descent}.rs`; `docs/architecture/adr/0014-vertex-morph-attribute-geomorphing.md`; `11-VERIFICATION.md`.
- Not consulted: Context7 / web (no external API question; wgpu vertex attribute limit of 16 is from training, ASSUMED).

## Metadata

Confidence: stack HIGH (no change), architecture MEDIUM (cause magnitude unmeasured), pitfalls MEDIUM. Valid until the shader or payload layout changes.
