# ADR-0151: Roof courses, stepped window surrounds, village ambient occlusion and a warm ground

Status: accepted (v1.38)

## Context

After v1.37 (60 fps average on the Arc B580) the village still read as boxes with textures: the roofs were flat textured planes, the eaves and rakes had no edge, plain plaster windows had one flat frame, and nothing was dark where surfaces meet. The village had never switched on the engine's ambient occlusion pass (`SceneState::ao`), and the environment's ground below the horizon was almost black, so a shaded wall's ambient term had no bounce. Much of the rest the task list asked for was already modelled in earlier milestones (real window openings 0.2 m deep, frames, sills, quoins, string courses, rafter tails, timber proud of the plaster, a plinth).

## Decision

- Roof courses (`kit::town::slab_with`, `tile_courses`): a tiled or slate slope draws its top face as courses 0.22 m up the slope; each course starts 4.5 cm proud at its butt and tapers flush under the next, with a step face looking down the slope. The slab's top face is replaced, not covered, so there is no overdraw; the cost is 4 triangles per course (about 290 to 400 triangles per roof). Thatch keeps the plain face. UVs run continuously up the slope. Triangular hip ends close at the apex.
- Fascia boards along the eaves and bargeboards along gable rakes (timber, standing proud of the roofing), so the roof edge has a thickness.
- Plain plaster windows get a second stone step, a projecting lintel and a cornice (timber-framed ones keep their frames).
- `village --ao <0..2>` (default 1.5, 0 off): `SceneState::ao` with a 0.9 m reach and a 1-pixel denoise. The village shaders and the engine pass are otherwise unchanged. Planets never enable it.
- `ao.wgsl` `tap` returns before its two texture loads when the tap is outside the denoise radius (weight 0 anyway; the sums are identical). The host unrolls all 49 taps, so the denoise cost the same for radius 1 as for 3: 0.46 ms, now 0.10 ms.
- `sky::ground_bounce`: the environment's ground radiance is the cobbles' albedo (0.34, 0.26, 0.18) times the sun colour times sin of the elevation, plus the old dim ground, plus a faint warm lamp glow at the blue hour. This feeds the image-based irradiance through the existing environment, so no shader changed.

## Consequences

- Bench (3000-frame tour, B580, 1080p, release, same session, `docs/benchmarks/village_tour_v138.txt`): v1.37 tree 65.3 and 64.8 fps (15.3 ms); this tree 61.8, 60.6, 60.2 and 58.3 fps (one run at 54.7 fps overlapped a background file search and is discarded). Geometry alone measured 63.6 fps; geometry plus AO with the old denoise 58.4 to 58.8. So the milestone costs about 4 fps (about 1 ms: AO 1.0 ms, roofs and surrounds 0.3 to 0.5 ms) and the average sits at the 60 line, run-to-run noise about 1.5 fps. Item triangles 2.09 M to 2.16 M, draw calls 2062 to about 2081 (the four AO passes).
- Limits: the bounce is the environment's, not spatially varying: a shaded street gets the same warm term as a sunlit one, and walls do not bounce onto each other. A probe volume was not built (reasoned from the code, not measured): `bake_probe_volume` gives sky occlusion only (blocked rays are black, so no bounce without extending it), the volume is capped at 4096 probes and clamps at its edge, and it replaces the IBL diffuse everywhere, so the valley outside the grid would take the edge probe. The AO is screen space: it multiplies the lit colour (sun included), so it darkens sunlit corners too, and it sees only what is on screen.
- Not done: corner bevels (the corner quoins stay square), deeper reveals, dormers or hips as new geometry, chimney caps, tile instancing or parallax on roofs.
- Planets: the only shader change is the AO denoise skip, which planets do not run; `replay_dump` of `flight.path` is byte-identical (see the verification file).
