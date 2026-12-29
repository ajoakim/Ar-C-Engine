# 05 Reuse versus rewrite, module by module

Rule used: keep what is geometry/engine logic that already produces correct results, rewrite what
produces the defects in README. Line counts from the repo at this commit.

## Engine and platform (keep, no change planned)

| Module | Call | Reason |
|---|---|---|
| engine-render, sdk, GPU backend, shadows, IBL, instancing | Keep | The frames show correct lighting, shadow, fog and exposure. Relief via parallax occlusion, alpha-test cards (`gpu_alpha`) and emissive already exist and cover every need in 02 (leaf alpha, hard-edged damage relief, interior emissive). No engine feature is blocking the redesign. |
| `conventional-3d` `material_pbr`, `scene_builder`, `lab*` | Keep | Used as is by the material lab to preview WP1 recipes. |
| `texgen.rs` core: `Field`, `fbm`, `vnoise`, `hash`, `voronoi`, `par_rows`, `MaterialMaps`, tests | Keep | Good CPU-truth machinery with determinism tests; the new generators are written with it. |

## Texture generation (partly rewrite)

| Module | Call | Reason |
|---|---|---|
| `texgen::cobbles` | Rewrite | Voronoi cells give round pebbles, not bonded setts; colour palette is generic. Relief logic (dome + joint) is worth copying. |
| `texgen::ashlar`, `rock` | Rewrite | 8 fixed rows and 3 or 4 columns: the repeat and the `edge/0.05` soft mortar are what you see as jigsaw or flat. |
| `texgen::plaster`, `weathered_wall`, `WallWear`, `bake_wall` | Rewrite (keep damp/moss/streak ideas) | Soft `step` masks and a 2n x n bake stretched over 4 m produce D3. The wear *drivers* (height-based damp line, streaks) are sound and move into the new recipe. Depends on a photograph; removed. |
| `texgen::clay_tiles`, `slate`, `iron`, `leaves`, `thatch`, `weave`, `leather`, metals, `moss`, `turf`, `dirt_path` | Keep, adjust | Roofs look right in every frame. Iron and leaves get small additions (seams, atlas). |
| `texgen::timber`, `painted_wood` | Rewrite | Isotropic tile and per-beam variants (R16). |
| `photo_pack.rs` (`load_photo_set`, `tint_stones`, `blend_crevices`) | Retire from the village | It is the source of D1 and D2; the user's rule is procedural only. The module may stay for the SDK's glTF/photo import tests but `look.rs` stops calling it. |

## Village app (apps/village-demo)

| Module | Call | Reason |
|---|---|---|
| `look.rs` (1814 lines) | Rewrite the surface table, keep the machinery | `def`, `photo`, `Ph`, `cached_set`, `wall_bake`, `prebake`: the table and the photo route are replaced. Keep `Weather`, `state_factors`, `wet_gloss`, the prebake cache, `sway_of`. |
| `world.rs` (2011) | Rewrite layout, keep terrain helpers | `height`, `river_z`, `bend`, `horizon_*`, castle terrain and `occupied` stay. `row`, `compute_buildings`, `LAMPS`, `CRATES`, `pots`, `clutter`, `lines` are the source of the regular rows and centreline lamps (D9, D11): replaced by the plan in 01 and by `dressing`. |
| `build.rs` (1943) | Keep, edit | Scene assembly (surfaces to meshes to materials, LOD, shadow caster setup) is correct; only the calls change. |
| `scene.rs`, `sky.rs`, `anim.rs`, `physics.rs`, `bounce.rs`, `bench.rs`, `flicker.rs`, `headless.rs`, `trace.rs`, `modelview.rs` | Keep | Not part of the defects. `flicker`/`bench` are the safety net for the redesign. |
| `tour.rs`, `qa.rs`, `assets/closeups.ron`, `walk.ron` | Keep and extend | New files for the acceptance walk and a `--street-audit`. |

## Kit (extensions/conventional-3d/src/kit)

| Module | Call | Reason |
|---|---|---|
| `builder.rs` (395) | Keep, extend | The `MeshBuilder` (quad, cuboid, beam, extrude, revolve) is fine and tested; add `sweep`, `tube`, `loft`, `extrude_with_holes` in step 0. Everything round comes from `revolve`/`tube`, so raising segments is one argument. |
| `mod.rs` (395) | Keep, extend | `Parts`, `Surface`, `hash01`. Add the new `Surface` variants in step 0. |
| `town.rs` (4482) | Split: keep the structural geometry, rewrite the detail layer | Keep (re-export and reuse): `roof` and `zwerchhaus`, tile courses, `arch_ring`, `arch_points`, `clock_gate`, `round_tower`, `castle`, `stone_bridge` (re-skinned), `town_wall`, `warp`/`subdivide` (crooked walls with exact-rectangle windows are tested), oriel/bay/turret *shapes*. Rewrite (new files in `kit/facade`, `kit/metal`, `kit/plants`): `wall_face` openings and windows (D4), `dressed_stone`/`plinth` (D2), the `drainpipe` block (D5), `hanging_sign`, `hanging_lantern`, `street_lamp` (D10, D11), `flower_pot`, `vine_row`, climbers (D8, D9), door building, bressumer/jetty stack (D12), turret cone UVs (D7). The 4.5 k line file is too big to patch safely, so the old file stays, frozen, as the fallback until WP6 flips the world to the new heroes; then it is trimmed to the shared helpers. |
| `buildings.rs` (992) | Rewrite/retire | Phase 90 house, church, mill, `bridge` (the stretched-wood bridge, D7). Superseded by town.rs houses and by WP5 for bridge, mill and church. |
| `clutter.rs` (578) | Split | Barrels, crates, carts, hay, stacks: keep logic, rebuild round props (ADR-0167 did the segments; hoops and staves get real geometry). Banner, laundry, pennant: rewrite (cloth, D10). |
| `props.rs` (559) | Keep, adjust | Bench, table, well, bucket, barrel, tankard are acceptable; tavern interior stays. Adjust segments and UVs. |
| `structures.rs` (888) | Keep, audit | `stepped_street`, `lane_arch`, `balustrade`, `jetty`, `rose_bed`, `rowboat`, `reeds`: good structure; audit UVs (R16), remove the grass-strip `wall_moss` felt. |
| `terrain.rs` (165) | Keep | |
| `trees.rs` (482) | Keep, retexture | Trees read fine at distance; swap the leaf material to the atlas. |

## Honest summary

- The renderer, lighting, terrain, camera and QA tooling are in good shape. Do not rewrite them.
- About 35 percent of the kit (roofs, arches, towers, castle, warp, bridges' ring geometry, crooked walls) is sound.
- The defects come from (1) photographs tinted and blended, (2) detail built as one box plus one flat colour, (3) placement that
  repeats lines of pots and lamps. The fix is content: materials, facade parts, metalwork, plants, plan.
- Risk: the facade rewrite (WP2) is the largest and the most coupled to `town.rs`. The mitigation is the frozen old file and the
  step-0 stubs, so the village is always buildable and the old art is the fallback until the new heroes pass the audit.
