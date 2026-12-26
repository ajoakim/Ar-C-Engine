# ADR-0152: Bay windows, hipped roofs, bulging walls and baked bounce light

Status: accepted (v1.39)

## Context

After v1.38 the village still read as straight-edged boxes with flat lighting. Roofs had courses and the walls had relief of a few centimetres, but every house was a plain box under a gable, the walls were true planes, and the only bounce was one warm term in the environment's ground (`sky::ground_bounce`), the same in a sunlit square and a shaded lane. ADR-0151 reasoned that the existing probe volume could not carry a spatial bounce: it bakes sky occlusion only, it is capped at 4096 probes, and it replaces the image-based diffuse everywhere and clamps at its edge.

## Decision

Geometry (`kit::town`, `world::row`):

- `TownSpec::bay`: a canted three-facet timber bay of one or two storeys (`bay`), floor at the first upper storey, on three stepped corbels over the ground storey, a window in each facet of each storey with sill, header, jambs, posts and rails, and a hipped roof of its own. It ends 0.5 m under the eaves. Wider and taller than the one-storey oriel, which stays.
- Hipped dormers (three slopes to a short ridge) join the shed and gabled ones.
- Hips were already in the kit but chosen for 10 per cent of near-square houses only. The row layout now makes 21 per cent of the houses hipped and 11 per cent half-hipped, with the ridge along the long axis (the hip toward the street, `gable_front`), and gives a canted bay to about half of the upper-storey houses at least 5.8 m wide that have no wing or turret.
- `TownSpec::bulge` (0.08 to 0.2 m): `warp` first pillows the walls. `subdivide` cuts every edge of the non-roof surfaces over 1.5 m at its middle (a triangle becomes 2, 3 or 4 by how many of its edges were cut, so a thin strip is cut along its length; whether an edge is cut depends on its length alone, so faces that meet stay joined; inside faces are left alone). `bulge_at` moves each vertex by a smooth field (sine families about 6, 3.7 and 3 m long, zero at the foot and at the eaves, front and back walls along z, side walls along x), and the normal goes by the inverse transpose of the field's Jacobian, so the bulge shades. Windows, beams and shutters move with the wall they sit on. The tavern keeps its straight walls (its interior is built for a plain box).

Bounce light (`engine-render`, `lit_textured.wgsl`):

- `bake_bounce_volume(origin, spacing, dims, samples, &BounceScene)`: boxes (centre, half sizes, yaw, albedo) and a ground plane with an albedo, a sun colour and direction and a constant sky fill. From every probe a Fibonacci fan of rays finds the nearest surface within `reach`; that surface sends back `albedo * (sun * (n . l) * visible + fill)` (the lit shader's own convention), projected on the L1 basis and cosine-convolved exactly as `bake_probe_volume` does. Rays that leave the scene add nothing: the sky is already in the environment. Probes inside a box or under the ground take the mean of their open neighbours (three sweeps), so the blend at a wall does not darken. Rows of probes bake on `available_parallelism` threads; the result is the same for any thread count.
- `ProbeSettings::fade` (default 0): above 0 the volume is added to the ambient (environment or constant), with a weight of 1 inside the grid falling smoothly (`t * t * (3 - 2 t)`) to 0 over `fade` metres outside it; 0 keeps the replace-and-clamp mode of Phase 26. Shader mode `ext.mode.w == 2`, `ext.probe_params.z` holds the fade. The CPU twin is `ProbeVolume::evaluate_added`; `an_added_probe_volume_fades_out_and_matches_its_cpu_twin` (conventional-3d `gpu_lighting`) checks the shader inside the grid, half way through the fade and far outside, to 3/255. `MAX_PROBES` is 8192 (a 0.5 MB storage buffer).
- `village --bounce <0..2>` (default 1.5, 0 off): `village_demo::bounce` makes boxes of the town's buildings (house walls in their paint colour, a roof box, the church, mill, gate, towers and walls in stone) and bakes 42 x 4 x 40 probes 3 m apart over the streets at the start (the sun is fixed per run). Indoors the strength is scaled by the same dimming as the sky's ambient. With the volume on, the environment's ground keeps 0.35 (not 0.9) of the sunlit-cobbles term: the streets' bounce comes from the volume and the environment keeps the open country.
- No new `.wgsl` file; `lit_textured.wgsl` already has its row in the parity table (the probe ambient and its twin are tested in `gpu_lighting`). `engine-render` stays free of GPU types (`cargo xtask check-deps`).

## Consequences

- See `.planning/milestones/v1.39-MILESTONE-AUDIT.md` and `docs/benchmarks/village_tour_v139.txt` for the numbers (bench, triangles, bake time).
- Limits: the volume is L1 spherical harmonics on a 3 m grid, so the bounce is soft and directional detail below about 3 m is lost; it is one bounce (the bounce of a bounce, and the lit windows and lamps, are not baked); buildings are boxes (a gable or a bay does not shadow or reflect as its real shape does); the sun is fixed for the run (a moving sun would need a rebake; the bake was not timed separately); the town's ground is the plateau plane (the slope to the mill and the bridge is not modelled), and probes sit 1.5 m or more above the cobbles, so a surface at the ground clamps to the lowest probe. The bounce adds a few levels to a picture (the measured mean is in the audit): it is a physical term of a few per cent of the sky's ambient, visible mostly as warmth on shaded walls facing lit ones.
- The bulge moves the outside of a wall by up to 0.2 m while the unsplit inside face stays: the wall is 0.3 m thick, so where the bulge goes inward it can be thin; no collision uses these meshes. Tilted window frames follow the wall (they read as old houses, but the strongest ones lean visibly).
- The silhouette test counts roof shape, bay, wing and turret only; chimneys, dormers and eaves vary every house but are not counted.
- Not done: corner bevels, deeper reveals, roofs that bulge, Zwerchhaus (a gabled wall dormer through the eaves), a second bounce, a rebake for a moving sun.
