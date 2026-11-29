# Summary: smooth shorelines and cloud stripes

Changed: `planetary-core` (`heights.rs` shoreline field, payload v7, tests), `planetary-dataset`
(`ref_level` of a surface sample), `planetary-terrain` (uploader), `engine-render-wgpu` (`lit_textured.wgsl`,
`post.wgsl`), `engine-sdk` (`Runtime::backend_mut`), `planetary-app` (`orbit_review.rs` harness and tests,
`planetary_flight` replay with `--dataset`), ADR-0026, `docs/limitations.md`. Not touched: LOD bounds, mesh
geometry, procedural planets and goldens, the untracked data files.

## B: cloud stripes (root cause, fix)
Not a resize bug: a fresh window of 1000x656, 1300x756 or 1000x700 shows the bars, and so does 1920x1080
(a resize only reaches those sizes). `fs_clouds` picked the full-resolution depth texel with
`vec2<i32>(uv * screen)`; the float round trip lands on a neighbouring row or column at many sizes, the texel
was unprojected with the half-pixel centre ray, and at a grazing angle one texel moves the surface distance by
tens of kilometres, so the march end jumped per row or column and whole rows kept or lost their cloud. Now the
texel is `2 * ip` (integer), unprojected with its own centre, projected on the pixel ray. Ignored GPU test
`cloud_pass_does_not_stripe_at_any_size_or_after_resize` (eight sizes, fresh and after live resizes, row and
column ripple of the luminance, bound 0.32): before the fix worst 1.57, after 0.16. Contact sheets at 400, 1000,
2218, 5000 and 12000 km, 1123x945 and 1920x1080, low, medium and high, before and after: stripes gone at 1080p
(ripple 0.38 to 0.81 before, 0.07 to 0.10 after) and at 1000x656 (0.96 before, 0.15 after); sizes that never
showed it are unchanged. Cloud pass cost at 1080p unchanged (medium 0.24 ms against 0.29 ms, noise).

## A: shoreline
Shoreline field per vertex (ADR-0026): signed height above the bordering water level, a quarter of the vertex
spacing as clamp, 16 bits, 0.5 at the shore, interpolated and thresholded in the fragment with a one pixel ramp;
albedo, normal and material id follow the coverage; wet ground band and pale shallow line, pixel based, faded
with the distance and held within 0.02 of the field of the shore. Lakes keep a floor of a twentieth of the clamp
on both sides (their surface is flat in the data), values with every surrounding node of one kind keep a margin
of a tenth, so no flat floor is a blend. Payload v7 (v5 and v6 decode as before); packs without the water sidecar
work (rendered, smooth).

Measured (shoreline roughness in pixels, mean second difference of the located edge row; before, after): Bahamas
hex 300 m 0.27, 0.17; Nile hex 300 m 0.42, 0.31; Nile cube 0.30, 0.21; Bahamas cube 0.09, 0.07. Ignored GPU test
`shoreline_is_smooth_at_300_m` fails on the old build (0.281 against the bound 0.22) and passes on the new one.

## Visual review (every sheet viewed)
Before and after pairs at 5, 30, 100, 300 m, 1 and 10 km, hex: Bahamas (gentle beach), Norway (Sognefjord,
steep), Victoria (lake), Nile mouth, Dead Sea; cube: Bahamas, Nile, Norway; below sea level land (Qattara at 500 m
and 20 km, Dead Sea at 40 km): land stays land and the lake keeps its shape; sunrise limb at 96 km, two poses:
mean difference 0.003 of 255, at most 26 pixels differ by more than 8. Sheets in
`C:/Users/Arpa/AppData/Local/Temp/claude/C--development-Ar-c-engine/6313538b-fdb3-47ea-acfa-fa8e7e203d5d/scratchpad/fix16`: `sheet_<place>_<topology>.png`, `sheet_clouds_*.png`, `sheet_depressions.png`, `sheet_sunrise_limb.png`;
single frames in `before`, `after`, `cl_before`, `cl_after`, `misc_before`, `misc_after`, `oldpack`.

## Still wrong, plainly
- Lakes: the data has no sub-node shore (flat surface), so the shore is the midpoint between vertices with the
  data deciding only where the land slopes: Lake Victoria and the Dead Sea shore still show small teeth at
  100 to 300 m (about as before, smoother at 5 and 30 m and at 1 km).
- Steep coasts (Norway) keep tooth-like corners at 5 and 30 m where both vertex values saturate (one score even
  rose, 0.24 to 0.38 at 30 m); the faceted slope under the shore is the mesh's own.
- Cube topology still shows a few one-pixel steps at 30 m (Bahamas) and a kink at 5 m (Nile).
- The water is painted on the lower part of a coastal slope, up to an eighth of the vertex spacing above the
  water level; geometry is not changed.
- Two poses over Lake Victoria (5 m and 11 km above it) made the GPU readback time out (10 s) on the old and the
  new build alike; retried at a nearby pose they render. Not investigated.
- The sunrise pose of the report was not recorded; the two reconstructions are not that picture, only the
  comparison before and after is meaningful (identical).
- A timing of whole frames at 1080p (coast 300 m: 8.7, 7.1 ms; orbit 400 km: 3.9, 4.7 ms, before then after,
  median of three) is inside the run-to-run noise; no per-pass GPU timestamp exists for the terrain pass.

## Gates
fmt, clippy -D warnings --workspace --all-targets, tests of the workspace, `cargo test -p xtask --locked`,
`cargo deny check`, check-deps (and the negative fixture), check-canary; mesh ratio 0.898, 0.854, 1.071, 1.114
(limit 1.5); strict descent (8 ms): procedural hex and cube, dataset hex and cube PASS (worst band p95 of the
rows seen: 6.2 ms hex dataset, 2.5 ms cube dataset).
