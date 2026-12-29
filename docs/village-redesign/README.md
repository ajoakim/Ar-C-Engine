# Village redesign (v2): index and diagnosis

Status: design only. Nothing here changes code. Read in this order:

1. [01-design-brief.md](01-design-brief.md): plan of the town in metres, sight lines, the eight hero building types.
2. [02-detail-rules.md](02-detail-rules.md): the street-level checklist every asset must pass (testable rules, numbered R1..R40).
3. [03-materials.md](03-materials.md): target albedo/roughness per material and the procedural recipe for each.
   Sourced numbers and their URLs are in [research-materials.md](research-materials.md) (written by the
   visual-accuracy-researcher pass; where it disagrees with 03, the sourced number wins).
4. [04-build-plan.md](04-build-plan.md): six independent work packages (separate worktrees, disjoint files), integration order, the acceptance walk.
5. [05-reuse-vs-rewrite.md](05-reuse-vs-rewrite.md): honest call per module.

## What the 26 tour frames actually show (J:/Development/tourrev, tour_00..72, every 3rd or 4th frame)

The engine is not the problem. Lighting, shadows, relief on the cobbles' joints, roof tile, fog and
the lit-window mood are good. The failures are all in the *detail layer*: assets that are one box
plus one texture, and textures that come from scaled photographs (the `photo_pack` path in
`apps/village-demo/src/look.rs`) tinted and blended after the fact. Each defect below is tied to
frames you can open and to the code that makes it.

| # | Defect (what you see at 1.7 m) | Frames | Root cause in code |
|---|---|---|---|
| D1 | Cobbles: saturated orange and red blobs with soft, bleeding edges, pillow-shaped stones, same stone size everywhere | 00, 06, 15, 46, 52, 64 | `photo_pack::tint_stones` flood-fills a photograph's height map and multiplies a warm palette; stones merge or split, edges are not the joints. Palette is far above real sett colour. |
| D2 | Quoin/pillar stones: giant (0.6 to 1 m) blocks with a diagonal "jigsaw" crack pattern, stacked like pillows, corners cut off | 21, 27, 40, 48, 56, 64, 68 | `dressed_stone` (town.rs) extrudes chamfered blocks and gives each "its own piece of the stone texture" at `uv` 1.0 to 1.5 per tile; a photo of rubble is stretched across a single ashlar. Texture scale is 4 to 6 times too big. |
| D3 | Plaster loss: blurred, smudgy blobs with a brick or stone patch inside whose edge is also blurred; beside them razor-sharp stone | 09, 15, 18, 24, 36, 40, 60, 66, 68 | `WallWear`/`bake_wall` (texgen.rs): `step(0.70, 0.755)` soft threshold on 9-cell fbm, rim as colour only, baked into a 2n x n texture stretched over 4 m: roughly 100 to 200 px/m, so the edge is 1 to 3 cm of blur. Damp clouds (36, 44, 58) are the same low-frequency fbm: reads as dirty watercolour. |
| D4 | Windows: flat uniform yellow-white rectangle, 1 to 3 bars or none, no room behind, pane is the brightest thing in frame, many too big (1.1 to 1.4 m wide, oriel panes 1.5 m) | 00, 12, 15, 21, 30, 42, 48, 70 | `Surface::Window` is one emissive quad at z = -0.2 plus 1 to 2 timber cuboids. No interior, no per-pane variation, no glass reflectance. |
| D5 | Pipes/downspouts: thin smooth vertical pole, no brackets, no collar, ends in mid-wall or in a point; sometimes just a wire | 30, 44, 56, 66 | `drainpipe` is one `cuboid` 0.1 m from y=0.2 to eave; the gutter is a square beam. Nothing is built at either end. |
| D6 | Doors too tall and too wide (3 m or more) with a flat plank texture; arch doors with huge frames | 32, 40, 58, 64, 70 | Door slot is sized from the wall module, not from a human. |
| D7 | Wood grain stretched into streaks: the inverted turret cone, bridge arch edge, bressumer stacks | 24, 27, 58, 72 | UVs are per-face metre-based on one axis; on cones and arch ribs one axis is compressed. No isotropy rule, no per-beam UV. |
| D8 | Ivy and climbing roses: flat dark diamonds and squares sticking out of the wall like confetti, 12 to 20 cm, red poppy discs | 03, 44, 48, 56, 60, 66 | `vine_row`/`climbers` emit opaque 4-vertex cards with a flat texture; no stems, no overlap, no leaf-shaped alpha. |
| D9 | Bushes in pots: spiky, faceted tufts; identical pots in regular rows every 3 m on both sides of every street | 06, 12, 15, 18, 21, 64 | Card clusters with one texture; placement is a line of pots, not dressing. |
| D10 | Signs and cloth: flat red square with a plain white square, flat yellow and white laundry rectangles, blank lantern box, awning without sag | 09, 12, 15, 18, 40, 56, 60, 66 | `Surface::Cloth` is a flat colour; `hanging_sign` board is a cuboid with a brass cuboid on it. |
| D11 | Plain tapered pole lamps in the middle of the street, no base, bracket or crown | 06, 12, 15, 21, 40, 46 | `street_lamp` is a revolve with 6 profile points; `LAMPS` sit on the centreline and block the view. |
| D12 | Jetty "layer cake": stepped planks under each storey, flat shaded | 12, 18, 21, 58 | Jetty is rebuilt per storey as stacked beams without joists, brackets are single wedges. |
| D13 | Faceting: round things with 6 to 12 sides (lantern posts, turret cones, barrel hoops, pot rims) | 06, 24, 36, 66 | Low `segments`. |
| D14 | Texture seams: a horizontal dark line across the paving where square meets street; wall bake blotches repeating | 24, 42, 44 | Paving patch edge and wall bake period. |
| D15 | Mid-wall endings: corner stones that stop, beams that stop in plaster, sill with nothing under it | 18, 21, 36 | Parts placed by offsets, not attached to a structural element. |

## What is good and must be kept

- Cobble relief and the *way* the joints catch light (D1 is colour only; the height field is right).
- Warm/cool dusk grade, lit-window mood (ADR-0166), roof tile texture, fountain basin, hay and barrels.
- Crooked-wall `warp`, tessellated bulge, corbelled bay and oriel geometry, the lane arch.
- The renderer: parallax relief, alpha-tested cards, instancing, shadows, IBL (see 05).
