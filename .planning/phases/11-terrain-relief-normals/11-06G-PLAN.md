---
phase: 11-terrain-relief-normals
plan: 06G
type: execute
wave: 12
depends_on: ["11-06F"]
files_modified:
  - extensions/planetary/planetary-core/src/terrain.rs
  - extensions/planetary/planetary-core/src/mesh.rs
  - extensions/planetary/planetary-core/src/lib.rs
  - extensions/planetary/planetary-core/src/lod/model.rs
  - extensions/planetary/planetary-terrain/src/palette.rs
  - extensions/planetary/planetary-terrain/src/system.rs
  - extensions/planetary/planetary-core/tests/earth_stats_v3.rs
  - extensions/planetary/planetary-core/tests/belts_v3.rs
  - extensions/planetary/planetary-core/tests/*.rs
  - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
  - .planning/phases/11-terrain-relief-normals/11-06G-SUMMARY.md
  - .planning/ROADMAP.md
  - .planning/STATE.md
autonomous: true
gap_closure: true
requirements: [TERR-01]

must_haves:
  truths:
    - "User verdict on 11-06F (hex L3, 5000 km): the planet does not look natural. Every range is the same leaf shape with a brown core and green rim; a regular triangle lattice of thin spokes with star junctions (the 1600 km jittered cell grid) shows across the globe; interiors are a uniform rough texture with no crest line or valley structure; ranges are evenly spaced; plains are a cream wash and flat low areas render near-pure-white blotches."
    - "Revised goal (user, mid-plan): get as close to real Earth terrain as possible, measured against published general Earth statistics, using real geology as the model (continent/ocean split, hypsometry, orogens on continental margins, plateaus, hot-spot chains, old versus young ranges, drainage valleys) and real land-cover logic for the colour."
    - "Generator v3 only; v1 and v2 stay bit-identical (goldens). Soundness tests (2000 pairs, relief 1/2/3, cube and hex) stay strict; LodModel dE and the new terms are re-proved. Cost gates (mesh ratio 1.5, strict descent 8 ms) are not loosened."
    - "Colour: a v3 palette with effective altitude (altitude plus a sin^6 latitude term), moisture (mask lowered in the subtropical belts), slope rock, water column kept away from the repeat-sampler edge."
    - "Realism is measured: tests/earth_stats_v3.rs prints and bounds the hypsometry (land share, mean and median land elevation, share above 1/2/4 km, slope by altitude, belt slopes) against published general Earth figures."
    - "Mandatory visual review at orbit 5000/2000/800 km, regional 250/100 km, local 30 km to 0.3 km, relief 1/2/3, hex and cube, judged against real-Earth character; remaining artificial features recorded plainly."
    - "No push, no flight verdict, no default flip, no v3 goldens, no requirement ticks. Remaining gaps become follow-up plans 11-06H."
---

<objective>
Gap fix: replace the cell-border belt envelope by an irregular, clustered, multi-scale belt field with plateaus, hot-spot chains, drainage valleys and a continent-aware placement; add a continent shift so land is a 28 percent minority; add a land-cover palette; add a measured Earth-statistics diagnostic; keep every soundness and cost gate.
</objective>

<tasks>
<task type="auto"><name>Task 1: field and colour previews</name><action>Temporary (uncommitted) equirect/orthographic scan of the height field and the real palette, and the zz_look GPU harness extended with seed, topology and lit sites.</action></task>
<task type="auto"><name>Task 2: terrain.rs envelope, continent shift, plateaus, valleys; LodModel re-proof</name><files>terrain.rs, lod/model.rs</files><action>Implement, tune against previews and renders, prove each new term in the LodModel documentation.</action></task>
<task type="auto"><name>Task 3: colour (mesh.rs climate attribute, palette v3, morph fix)</name><files>mesh.rs, palette.rs, system.rs</files><action>Effective altitude and moisture, water column off the sampler edge, built-attribute inversion for morph targets.</action></task>
<task type="auto"><name>Task 4: tests, recalibration, Earth statistics, gates</name><files>tests/*.rs</files><action>Update users of the changed functions, recalibrate bands with justification, add earth_stats_v3.rs, run fmt, clippy, tests, mesh ratio and strict descents.</action></task>
<task type="auto"><name>Task 5: ADR-0020 item 12, SUMMARY, ROADMAP, STATE</name><action>Document, including the honest list of what is still not real.</action></task>
</tasks>
