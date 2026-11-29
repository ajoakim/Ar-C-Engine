---
phase: 14-real-earth-dataset-planet
plan: 05b
type: execute
wave: 5
depends_on: [14-05]
files_modified:
  - extensions/planetary/planetary-dataset/src/{water.rs,reader.rs,lib.rs}
  - extensions/planetary/planetary-bake/src/{water_bake.rs,main.rs,lib.rs}
  - extensions/planetary/planetary-core/src/{heights.rs,terrain.rs,lib.rs,lod/model.rs}
  - extensions/planetary/planetary-terrain/src/uploader.rs
  - crates/engine-render-wgpu/src/shaders/lit_textured.wgsl
  - docs/{sdk-usage.md,limitations.md,architecture/adr/0021-dataset-backed-planets.md}, .planning/{ROADMAP.md,STATE.md}
autonomous: true
requirements: [DATA-* (not yet defined)]

must_haves:
  truths:
    - "User report on 14-05, two screenshots: (A) over Libya and Egypt land below sea level (the Qattara depression, other Saharan depressions) draws as flat grey-blue water because water was every point at or below zero height, which also flattens the geometry; (B) over Los Angeles and the Channel Islands the data-driven detail produces one uniform pebble texture over all land at 100 to 300 km that hides the real structure (Transverse Ranges, basins) and repeats."
    - "A: a surface class layer (water.idx, water.pack) is baked as a sidecar beside an unchanged pack by a new command (`planetary-bake bake-water`) from the pack's own heights and colour layers, in minutes. Ocean is the below-sea-level region connected to the global ocean (exact 4-connected labelling of the finest lattice, joined across the cube edges by integer cube coordinates). A depression that is not connected is land and keeps its real negative heights. Inland water (lakes, the Caspian, the Dead Sea, the Salton Sea) is found by colour, opened by one node, labelled, and flattened at the level of its shallowest nodes. A pack without the layer keeps the old rule and loads unchanged."
    - "Geometry: water is flat at its level (sea 0, a lake its own), land is the real height clamped to the stored range of its tile's land nodes (so bounds stay sound), cell ranges are the union of the land range, level 0 and the lake range of the subtree, the global LOD height range reaches the lowest land and lake."
    - "The depth tint of open water is read one level coarser than the finest data (continuous across the sparse boundary), which should remove the straight tint line seen over the Great Barrier Reef."
    - "B: the fragment detail fades with the metres a pixel covers (strong within a few km, gone beyond tens of km), its amplitude follows the relief character and the land cover, its octaves are warped and drift in weight across the landscape (a non-repeating low-frequency field per vertex), and the geometry detail is damped near water, varies in amplitude across the landscape and is anisotropic on rugged ground, all inside the existing cap."
    - "Procedural goldens, payload v6 and the colour vertex layout are unchanged; nothing under target/ is committed; packs only gain sidecar files or go to new directories."
---

<objective>
Fix the two defects the user saw on 14-05 and judge the result by rendering the exact two poses and the listed places before and after, on both topologies.
</objective>

<tasks>
<task type="auto"><name>Task 1: water class layer</name><action>`planetary-dataset::water` (format, codec, reader, aggregates for bounds), `planetary-bake::water_bake` (labelling, ocean, lakes, levels), `bake-water` and `probe-water` commands, unit tests on synthetic lattices (flood fill across faces, corners and poles, basin stays land, connected inlet is ocean, lake by colour, one and four workers identical, codec and index round trip, old-pack fallback).</action></task>
<task type="auto"><name>Task 2: classes in the terrain</name><action>`HeightProvider` surface queries, `DatasetArm` sample, colour, roughness, detail near water, cell bounds, `LodModel` minimum height; depth tint at the coarser level.</action></task>
<task type="auto"><name>Task 3: detail by distance and class</name><action>Shader distance fade, relief and cover driven amplitude, domain warp, drifting octave weights from a per-vertex non-periodic field; geometry detail modulation and anisotropy.</action></task>
<task type="auto"><name>Task 4: gates, docs, visual review</name><action>fmt, clippy, tests, deny, deps, canary, mesh ratio, strict descent (procedural and dataset on both topologies); ADR-0021 notes, limitations, sdk-usage, summary; renders listed in the summary.</action></task>
</tasks>
