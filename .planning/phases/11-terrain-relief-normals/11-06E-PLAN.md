---
phase: 11-terrain-relief-normals
plan: 06E
type: execute
wave: 10
depends_on: ["11-06D"]
files_modified:
  - extensions/planetary/planetary-core/src/terrain.rs
  - extensions/planetary/planetary-core/src/lod/model.rs
  - extensions/planetary/planetary-core/tests/height_dist_v3.rs
  - extensions/planetary/planetary-core/tests/crease_v3.rs
  - extensions/planetary/planetary-core/tests/relief_v3.rs
  - extensions/planetary/planetary-core/tests/relief_scale.rs
  - extensions/planetary/planetary-core/tests/lod_bounds_v3.rs
  - extensions/planetary/planetary-app/src/lib.rs (LIGHT_AMBIENT only, if no golden changes)
  - docs/architecture/adr/0020-generator-v3-relief-and-height-derived-normals.md
  - .planning/phases/11-terrain-relief-normals/11-06E-SUMMARY.md
  - .planning/ROADMAP.md
  - .planning/STATE.md
autonomous: true
gap_closure: true
requirements: [TERR-01]

must_haves:
  truths:
    - "User feedback after flying 11-06D at relief 2 and 3: 'still too even' - uniform same-sized humps, no ranges, no dominant peaks, no cliffs, black shadowed blotches. Reference: five real-Earth mountain photos (green highlands, Himalaya, dendritic range, linear chain from orbit, Andes)"
    - "Only generator >= 3 changes; v1/v2 bit-identical (11-01 v2 mesh byte golden, GOLDEN_HEIGHTS_V1/V2, residual pins); exact IEEE ops only; pure function of direction"
    - "Mountain hierarchy: low-frequency range-spine field with linear structure driving amplitude (dominant ridge, foothills, basins), domain-warped ridged coordinates (meander, anisotropy), ridged-multifractal octave weighting (detail on ridges, smooth valleys), heavy upper tail with bell-shaped overall distribution, round_abs crease kept"
    - "Every new factor in a known bounded interval; LodModel terms re-proved per factor; soundness tests stay strict; max_relief within 9-11 km at relief 1"
    - "Cost gates hold: hex strict descent p95 < 8 ms at relief 1/2/3; mesh-ratio-check 3 2 1.5 after rm -rf target/criterion/mesh_build"
    - "Numeric bands in relief_v3 and the looseness-vs-v2 gate were calibration choices and may be recalibrated only with Earth-like justification, never weakening a soundness test or a cost gate; every change documented before/after in the SUMMARY and ADR-0020"
    - "Look is judged on offscreen renders (relief 1/2/3, hex, several altitudes, mountain/plain/coast) against the user's reference photos, up to 10 rounds"
    - "No flight verdict, no default flip, no v3 goldens, no requirement ticks, no push; terrain.rs changed so any flight approval is void"
---

<objective>
Gap fix: replace the single isotropic ridged layer of the v3 mountains term with a mountain hierarchy (range spine, domain warp, ridged multifractal, heavy-tailed peaks), iterate on rendered images, keep every soundness and cost gate.
</objective>

<tasks>

<task type="auto">
<name>Task 1: Render harness and BEFORE contact sheet</name>
<action>Temporary offscreen harness (not committed) rendering hex frames at relief 1/2/3 for 300 m, 1.2 km, 6.7 km, 20 km, orbit over mountain, plain and coast sites; contact sheet via PIL.</action>
</task>

<task type="auto">
<name>Task 2: Redesign mountains_shape (generator >= 3) and re-prove LodModel terms</name>
<files>extensions/planetary/planetary-core/src/terrain.rs, extensions/planetary/planetary-core/src/lod/model.rs</files>
<action>Iterate rounds: each round changes the shape, renders the sheet, judges against the criteria and the reference photos, records the result. Cost check after the first structural round.</action>
</task>

<task type="auto">
<name>Task 3: Tests, recalibration and gates</name>
<files>extensions/planetary/planetary-core/tests/*.rs</files>
<action>Rewrite shape-rebuilding controls (height_dist_v3, crease_v3), re-record relief_scale fingerprint, recalibrate documented bands, run relief_v3, lod_bounds_v3, normals_v3, cost gates, xtask, fmt, clippy, full core and app suites.</action>
</task>

<task type="auto">
<name>Task 4: Ambient, ADR-0020, SUMMARY, ROADMAP, STATE</name>
<action>Raise LIGHT_AMBIENT only if no golden or test expectation changes; document all changes; hand-edit ROADMAP and STATE.</action>
</task>

</tasks>
