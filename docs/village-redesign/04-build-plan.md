# 04 Build plan: six independent work packages

Goal: agents build in parallel, each in its own git worktree, touching disjoint files. The only shared
files (the `Surface` enum and the module list in `kit/mod.rs`, the `look.rs` material table, `lib.rs`
module lists) are changed once, in step 0, before the worktrees are cut. After step 0 a package edits only
the files it owns (new files wherever possible), so merges are conflict-free.

Cargo rules for every agent: `cargo -j 4`, target dir on J: (user config), `nice`/low priority,
CPU tests first (`cargo test -p conventional-3d -- <module>`); GPU renders only in the close-up
step and only a handful at a time. Repo rules (project-conventions): CRLF preservation, no
`Instant`, no `powi`/`log2` in CPU twins, `cargo fmt`, clippy clean; new doc flags go in
`docs/sdk-usage.md`. Add an ADR per package (ADR-0168 onwards) with measurements and pictures. Never name
any outside game or pack in code, commit text or docs.

## Step 0: contract commit (landed on master first; this is what it contains)

Everything below is in `extensions/conventional-3d` unless said otherwise. The village renders exactly as
before: the new `Surface` variants are emitted by nothing and are not in the village `ALL`.
- `Surface`: `Glass`, `GlassDark`, `Lead`, `PaintedIron`, `Daub`, `Lath`, `RubbleFill`, `SignBoard`, `LeafIvy`,
  `LeafRose`, `LeafHedge`, `Interior`, `Quoin`, `Kerb`, `Gutter`. Not added to `PALETTE` (that is the plaster
  colour pool a house draws from; extending it would change every existing house). `look.rs::def` has one
  neutral arm for them so it compiles; WP1 gives each its look and adds it to `ALL` (a surface in `ALL` costs
  a prebaked material, so it enters only when it has a real look).
- `kit/contract.rs` (frozen): `Terminal`, `FreeEnd`, `Contact`, `Round`, `RoundKind`, `Meta`, `Emblem`.
  `Parts` is now `Parts(map, Meta)`; `Parts::{end, hang, round}` declare facts for the audit and
  `place`/`scaled` carry them. A builder that declares nothing audits clean.
- Module APIs (all `Parts` out, pure CPU, empty bodies unless noted):
  - `kit::facade::{window(&WindowSpec), door(&DoorSpec), shutter(&ShutterSpec), opening_rect(OpeningKind) -> Rect}`
    (`opening_rect` is a real table), `kit::damage::{patches(seed, wall_w, wall_h) -> Vec<Patch>, Patch, Substrate}`.
  - `kit::metal::{gutter(len, seed), downpipe(h, seed), bracket(BracketKind, seed), lantern(LanternKind),
    sign(Emblem, seed), chain(len), door_hardware(HardwareKind)}`.
  - `kit::cloth::{awning(w, d, seed), banner(w, h, Emblem, seed), garment(GarmentKind, seed), bunting(a, b, seed)}`.
  - `kit::plants::{ivy(wall_w, wall_h, seed), rose(wall_w, wall_h, seed), shrub(seed, r), window_box(w, seed), grass_tuft(seed)}`.
  - `kit::street::{bridge, fountain, stairs, arch, barrel(seed), crate_box(seed)}` re-export today's geometry;
    `PropKind`, `Placed`, `StreetSpec`, `dressing(&StreetSpec, seed) -> Vec<Placed>` (empty until WP5).
  - `kit::hero::{HeroKind (A..H), Lot, hero(kind, &Lot, seed) -> (Parts, Vec<Vec3>)}` calls `townhouse` today.
  - `texgen::street::{TexClass, ClassSpec, class_of(Surface)}` (the section F table, used by the audit),
    `texgen::emblems::cell_uv(Emblem)`, `texgen::leaf_atlas::cell_uv(index)`: the atlas layouts, no pixels yet.
  - In `town.rs`: `roof`, `arch_ring`, `warp`, `subdivide`, `RoofSpec`, `Rigid` are `pub(crate)` (nobody edits `town.rs`).
- `MeshBuilder` (the only change to `builder.rs`, with tests): `sweep(path, profile, tile)`, `loft(rings, caps, tile)`,
  `tube(path, r, sides, tile)`, `extrude_with_holes(outline, holes, depth, tile)`, `recess(hole, z_front, depth, tile)`.
- `kit/audit.rs` and `tests/street_audit.rs`: `Subject`, `Check`, `Finding`, `SizeBand`, `registry()`, `subjects()`,
  `run()`, `coincident_faces()` (the ADR-0165 audit, moved out of `town.rs` tests) and `Parts::audit()`. Generic
  checks: WF, COPLANAR, R4 (declared free ends), R5 (declared hang points), R32 (declared segment counts),
  R16 (wood texel aspect), F (texel density against `texgen::street::class_of`), R1 (size band). Each package adds
  checks and subjects only in its own module (`checks()` and `audit_subjects()`); the registry concatenates them, so
  no two packages edit one file and `tests/street_audit.rs` never changes.

### File ownership after step 0 (one owner per file; `kit/mod.rs`, `kit/contract.rs`, `kit/audit.rs`, `kit/builder.rs`,
`texgen.rs`'s `mod` lines and `tests/street_audit.rs` are frozen: a change goes in a tiny integration commit)

| Package | Owns (edit freely) |
|---|---|
| WP1 | `texgen.rs` bodies, `texgen/street.rs`, `texgen/more.rs`, `apps/village-demo/src/look.rs`, `assets/village_surfaces.ron`, `tests/texgen_street.rs` |
| WP2 | `kit/facade/*` (incl. `mod.rs`), `kit/damage.rs`, `kit/hero/*` (incl. `mod.rs`), `tests/street_facade.rs` |
| WP3 | `kit/metal/*`, `kit/cloth/*` (incl. their `mod.rs`), `texgen/emblems.rs`, `tests/street_metal.rs` |
| WP4 | `kit/plants/*`, `kit/trees.rs`, `foliage.rs`, `texgen/leaf_atlas.rs`, `tests/street_plants.rs` |
| WP5 | `kit/street/*` (incl. `mod.rs`), `kit/structures.rs`, `kit/props.rs`, `kit/clutter.rs`, `kit/terrain.rs`, `kit/buildings.rs`, `tests/street_structures.rs` |
| WP6 | `apps/village-demo/src/{world,build,scene,tour,qa}.rs`, `assets/{walk_street,closeups_v2,tour_street}.ron`, `docs/qa/visual-qa.md`, `apps/village-demo/tests/street_acceptance.rs` |

Nobody but the final cleanup edits `kit/town.rs`.

## The six packages

### WP1 Materials and texel budget (owner: materials)
Files owned: `extensions/conventional-3d/src/texgen/street.rs` (new), `texgen/mod` re-exports,
`texgen.rs` (edit allowed: `cobbles`, `ashlar`, `timber`, `plaster`, `WallWear` replaced),
`apps/village-demo/src/look.rs` (edit: the surface table `def`/`photo`, remove photo path, hook new
generators, give the 15 step-0 surfaces their looks and add them to `ALL`), `apps/village-demo/assets/village_surfaces.ron`, `extensions/conventional-3d/tests/texgen_street.rs` (new).
Work: every recipe in 03 section 3; `edge()` helper; wet/snow states kept; the 150 MB texture budget test; px/m test.
Acceptance (CPU, no GPU): determinism, px/m band per class, joint ramp <= 3 texels, per-stone stdev
0.05..0.2, albedo gamut clamps, wrap-seam, wall panel pool memory. Fails the build if a class is mapped without a tile size.
Close-ups required (using `material_lab` and a quad, then the village close-up set): cobbles 0.5 and 1 m dry and wet; ashlar and
rubble 0.5 m and 2 m; each of 5 plaster colours with a patch of each substrate at 0.5 m (edge must be
hard and show relief); timber beam 0.5 m end and side; plank door; roof tile at 3 m; iron pipe sample; cloth
sample; leaf atlas sheet. Reads like the cobbles are the bar.

### WP2 Facade: envelope, openings, plaster layer (owner: facade)
Files owned: `kit/facade/*.rs` (new: `window.rs`, `door.rs`, `shutter.rs`, `frame.rs`, `jetty.rs`,
`plaster_layer.rs`, `quoin.rs`, `interior.rs`), `kit/damage.rs`, `kit/hero/*.rs` (the eight hero builders
composing the parts of WP2, WP3 and WP4 via the step-0 signatures), tests `tests/street_facade.rs`.
Does not edit `town.rs`: new hero code is written fresh in new files and borrows pure helpers
(`roof`, `arch_ring`, `warp`, `subdivide`), which step 0 already made `pub(crate)`.
Work: windows per R6 to R10 (all of it), doors per R14, shutters, stone frames, quoins per R9, jetty with
joists and brackets and bressumer, two-layer plaster wall with `damage::patches` hole-cutting, plinth and
kerb, thresholds, roofs reused, hero types A to H geometry (house shells, arcade, tower, gate, church).
Acceptance (CPU): R1, R3, R4, R5, R6, R7, R9, R10, R14, R16, R18 tests; windows pass the audit;
the quoin bounds; plaster hole polygons match `damage::patches`; no coplanar faces (existing
coincident-face audit from ADR-0165 extended); triangle budget per hero type (A under 60 k, whole street
of 14 lots under 1.2 M with LOD).
Close-ups: every window type at 0.5, 1, 2 m from the street at dusk and from inside at an angle (reveal, bars, interior
visible); each door type at 1 m; one quoin corner at 0.5 m; a plaster patch of each substrate at 0.5 m; jetty
underside from 1.7 m looking up; whole hero A, B, C front at 5 m; arcade of E from the square; the gate passage.

### WP3 Metalwork, drainage, signs, cloth, lamps (owner: metal)
Files owned: `kit/metal/*.rs` (new: `drain.rs`, `bracket.rs`, `lantern.rs`, `sign.rs`, `chain.rs`, `grille.rs`),
`kit/cloth/*.rs` (new: `awning.rs`, `banner.rs`, `garment.rs`, `bunting.rs`), emblem atlas in
`texgen/emblems.rs` (WP3 owns it), tests `tests/street_metal.rs`. WP3 does not edit `kit/clutter.rs` (WP5's file):
the old `banner`, `laundry_line`, `pennant_line`, `ragged_patch` stay there until the final cleanup removes them.
Work: R11 to R15, R29 to R31. Gutters, downpipes with hopper heads, collars, shoes, clips; all brackets and
chains; wall lanterns (cage with 8 faces, glass, glow core); the post lamp for the square; sign boards with emblems;
awnings that sag; bunting catenary; garments; window grilles; door hardware (hinge straps, handles,
knockers: owned here, used by WP2 through `kit::metal::door_hardware(kind)`).
Acceptance (CPU): R4 end audit (no pipe ends without cap/shoe/hopper), clip spacing 1.0 to 1.5,
segment counts (R32), sign has an emblem cell, cloth fold amplitude, catenary sag within 8 to 12 percent of the span.
Close-ups: downpipe full height at 1 m from the wall (top hopper, clips, collar, shoe), gutter end cap, a bracket
sign (bracket, chains, board front and back), wall lantern at 1 m, lamp post foot, awning from below and the front,
a laundry line, door hardware at 0.5 m, a window grille.

### WP4 Plants and living things (owner: plants)
Files owned: `kit/plants/*.rs` (new: `ivy.rs`, `rose.rs`, `shrub.rs`, `box.rs`, `grass.rs`), `kit/trees.rs`
(edit allowed), `foliage.rs` (edit allowed), `texgen/leaf_atlas.rs`, tests `tests/street_plants.rs`. WP4 does not edit
`apps/village-demo/src/build.rs`: WP6 owns it and calls the `kit::plants` functions from there.
Work: R23 to R28; ivy that grows from a root point along a wall by a stochastic L-system with the wall plane
as constraint; roses with canes and blooms; shrub volumes; window boxes; flower and grass tufts; replace the
flat leaf-card textures with the atlas (alpha-tested leaves with mips); trees keep their kit and get the atlas.
Acceptance (CPU): leaf size band, leaf count per m2, max standoff from wall 6 cm, no opaque quad cards
(every leaf card has alpha), stems are tubes (>= 8 sides), poly budget per m2 of ivy under 2.5 k triangles, 
cluster placement function returns no row with equal spacing (variance test).
Close-ups: ivy at 0.5 m and 2 m (leaf outline, overlap, stems), a rose on a wall at 1 m, a shrub in a pot at 1
and 2 m, a window box at 0.5 m, a grass tuft in cobble cracks, a tree crown at 10 m and 30 m.

### WP5 Street structures and props (owner: structures)
Files owned: `kit/structures.rs`, `kit/props.rs`, `kit/clutter.rs` (the prop parts: barrels, crates, carts,
hay, sacks, firewood, benches, stalls), `kit/terrain.rs`, `kit/street/*.rs` (`mod.rs` exists; new: `bridge.rs`, `fountain.rs`, `stairs.rs`,
`quay.rs`, `well.rs`, `kerb.rs`), `kit/buildings.rs` (retire: mill, bridge, church become new files in
`kit/street/`), tests `tests/street_structures.rs`.
Work: stone bridge with cutwaters, voussoir ring (stones as geometry), parapet 0.9 m with coping, soffit stone; the
fountain (kept at 48/32/48, with spout and mossy base); stairs with worn treads; quay wall; well with pulley; boat;
jetty (UV rule R16: boards along length); cart with iron-shod wheels; barrels with proper hoops and stave gaps; crates with
battens; hay bale with twine; benches, tables; kerbs and the gutter channel as a separate road-edge strip so the grass
strip disappears. Also the placement-scatter *function* `dressing(street, seed) -> Vec<Placed>` that implements R34
(clusters) in a new file `kit/street/dressing.rs` consumed by WP6.
Acceptance (CPU): R16 aspect-ratio test on every wood surface, R32 segment minimums, bridge geometry watertight
(no gaps between voussoirs and parapet), stairs rise 0.14 to 0.18, tread 0.28 to 0.34, cluster variance test.
Close-ups: bridge from the deck at 1.7 m and from the bank at 5 m; soffit from below 2 m; fountain basin at 0.5 m
and spout at 1 m; stair tread 0.5 m; barrel 0.5 m; cart; jetty planks from above 1 m; kerb and gutter at 0.5 m.

### WP6 Plan, tour, QA harness and integration glue (owner: plan)
Files owned: `apps/village-demo/src/world.rs` (rewrite of layout), `apps/village-demo/src/build.rs`
(placement code; edit allowed), `apps/village-demo/src/scene.rs`, `tour.rs`, `qa.rs`, `apps/village-demo/assets/{walk_street.ron,closeups_v2.ron,
tour_street.ron}`, `docs/qa/visual-qa.md` (update), tests `apps/village-demo/tests/street_acceptance.rs` (new).
Work: the plan in 01 (street polylines, lots, terminus rules, lamp rule, no pot rows); for each lot a `HeroKind`
choice by rule 01-section 5; the acceptance walk and close-up files; a `--street-audit` mode in the village binary that
runs CPU audits (R1 to R5, R16, R32, R34, R36) over the *placed* world and writes a table; a contact sheet maker and a
frame-by-frame review checklist file (CSV, one row per frame: defect codes D1..D15 plus new ones).
Until WP2 to WP5 land, hero builders return the old `townhouse` (step 0) so WP6 can lay out and walk the plan with today's
art. WP6 does not touch `kit/*`.
Acceptance (CPU): layout invariants (street widths, lot widths, terminus per street, no lamp within 0.6 m of a
walkway centreline, door-to-street clearance, no building overlaps (existing `occupied`), the castle visible from the three
listed positions via ray test on the height field + hero bounding boxes), tour path in free space (no eye inside a
solid), speed constant, 85 percent of keys `ground: true`.
Close-ups: top plan render (2 m/px, a hand-checked sheet), the seven sight lines of 01-section 2 as stills.

## Integration order

1. Step 0 contract commit (master).
2. Parallel worktrees: WP1..WP6 (WP6 depends only on step 0).
3. Merge order and why: WP1 (materials, safest, immediately improves old art: cobbles, ashlar, plaster); WP3 (additive
   parts); WP4 (additive); WP5 (replaces props/bridge); WP2 (largest; replaces facade); WP6 (switches the world to the
   new plan and the new heroes). Each merge: rebase, run `cargo test -p conventional-3d`, `-p village-demo` CPU
   tests and clippy, then the WP's own close-up set.
4. After each merge, WP6's `--street-audit` must print zero blockers for the parts that exist.
5. Integration agent (one) resolves `Surface` additions only if a later change needs one (rare, add in a tiny commit).
6. Delete dead code at the end: `town.rs` facade functions superseded by `kit/facade`, `buildings.rs`, `photo_pack`
   usage in `look.rs` (see 05).

## Street-level acceptance test (blocking, run by one agent at low priority)

1. Generate: `village --walk-frames apps/village-demo/assets/walk_street.ron --every-metres 2 --out target/qa/street_v2 --size 1920x1080`
   (the new flag is WP6: one frame per 2 m of path plus, at each of the 18 stops, three headings and a 0.5 m close-up of each wall
   within arm's reach). Roughly 150 frames. Run offscreen on the hardware adapter, `-j 4`, one process.
2. Route (about 620 m, constant 1.4 m/s eye 1.65 m): bridge south end -> bridge crown (castle) -> water gate -> Main Street south
   with the S-bend -> square (fountain, Rathaus arcade, inn) -> church terrace steps -> back across the square -> Bakers'
   Lane (arch, step) -> Step Street up -> castle gate view -> down, through the Gate Tower passage -> north wall walk
   -> quay and mill -> end at the bridge.
3. Inspect every frame: open each PNG at full size (not a sheet). For each frame fill the CSV row: for each
   defect code D1 to D15 and new codes, 0 or 1 with the pixel region. Two lenses: `visual-reviewer` (environment-and-materials) and
   `visual-reviewer` (composition), plus the author. A third pass by `visual-accuracy-researcher` if any
   realism claim is disputed.
4. Pass criteria: no frame has a D1..D15 defect at "blocker" severity (doors oversized, flat window, end-in-wall, blur beside
   sharp, leaf confetti, blank sign). At most 3 "minor" items per 20 frames, each logged with a ticket and an R-rule. The
   existing automatic gates still pass: `the_walk_stays_inside_its_frame_budget`, `--flicker`, `--flicker-compare`.
5. Failed? The finding is added to `02-detail-rules.md` (R39) with a test; the owning WP fixes it; the affected frames are re-rendered.
   The acceptance is finished only when a full re-walk passes in one run.
6. Evidence: the CSV, the contact sheets, and 12 full-size hero frames are saved in `docs/qa/street_v2/` with the ADR.
