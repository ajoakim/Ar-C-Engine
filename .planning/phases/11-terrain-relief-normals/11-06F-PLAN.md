---
phase: 11-terrain-relief-normals
plan: 06F
type: execute
wave: 11
depends_on: ["11-06E"]
files_modified:
  - extensions/planetary/planetary-core/src/terrain.rs
  - extensions/planetary/planetary-core/src/lod/model.rs
  - extensions/planetary/planetary-core/tests/height_dist_v3.rs
  - extensions/planetary/planetary-core/tests/crease_v3.rs
  - extensions/planetary/planetary-core/tests/relief_v3.rs
  - extensions/planetary/planetary-core/tests/relief_scale.rs
  - extensions/planetary/planetary-core/tests/surface_v3.rs
  - extensions/planetary/planetary-core/tests/normals_v3.rs
  - extensions/planetary/planetary-core/tests/belts_v3.rs
  - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
  - .planning/phases/11-terrain-relief-normals/11-06F-SUMMARY.md
  - .planning/ROADMAP.md
  - .planning/STATE.md
autonomous: true
gap_closure: true
requirements: [TERR-01]

must_haves:
  truths:
    - "User feedback (screenshot, alt 1107 km, hex L5): at orbit scale the 11-06E ranges read bio-organic: blobby islands and worm-like loops of rough bands around smooth plains blobs with soft halos, uniform rough texture inside bands. Real ranges are long roughly linear belts (100s to 1000s of km long, 50-300 km wide) with a sharp front on one side, a dominant crest with side spurs, and plains between belts."
    - "Cause: the range envelope E is a level-set band of isotropic 2-octave noise; level sets of isotropic noise are closed loops and worms, and the smoothstep falloff is the halo."
    - "Fix: E becomes a plate-boundary belt field: jittered 3D cellular (Voronoi) points, belts along cell borders (straight arcs, curved by a low-frequency domain warp), per-border strength (some borders carry no belt), asymmetric cross-belt profile (sharp front, gentle back), taper at cell vertices, back-side spur lobes. Exact IEEE ops only, pure function of the direction."
    - "11-06E detail hierarchy (domain warp, ridged multifractal, round_abs crease, range height M, bell-shaped heights, relief_scale) is kept; only E changes."
    - "LodModel dE re-proved; soundness tests (2000 pairs, relief 1/2/3, cube and hex) unchanged and strict; v1/v2 bit-identical; goldens pass; max_relief at relief 1 within 9-11 km; cost gates not loosened; bands recalibrated only with justification."
    - "Judged on offscreen renders at orbit scale (100 km to 3000 km) as well as 20 km down to 300 m, relief 1/2/3, plus replay_dump frames along flight.path; up to 10 rounds."
    - "No push, no flight verdict, no default flip, no v3 goldens, no requirement ticks. free_flight.rs is owned by another agent: not touched."
---

<objective>
Gap fix: replace the isotropic spine envelope of the v3 mountains term by a belt field with direction coherence, gaps and asymmetric profile, iterate on renders, keep every soundness and cost gate.
</objective>

<tasks>
<task type="auto"><name>Task 1: 2D field scan and orbit render harness</name><action>Temporary (uncommitted) scan of E on an orthographic disc and the zz_look harness extended with orbit jobs (100 km to 3000 km).</action></task>
<task type="auto"><name>Task 2: belt envelope in terrain.rs and LodModel re-proof</name><files>terrain.rs, lod/model.rs</files><action>Implement, tune against renders, prove dE per factor.</action></task>
<task type="auto"><name>Task 3: tests, recalibration, gates</name><files>tests/*.rs</files><action>Update spine_envelope users, re-record fingerprint, relief_v3 bands if needed, run all gates.</action></task>
<task type="auto"><name>Task 4: ADR-0020 item 11, SUMMARY, ROADMAP, STATE</name><action>Document.</action></task>
</tasks>
