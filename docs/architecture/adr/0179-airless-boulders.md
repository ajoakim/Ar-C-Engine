# ADR-0179: boulders on rocky airless worlds

Status: accepted (implements option 1 of ADR-0177)

Decision: instanced rock meshes placed on the CPU, drawn through the existing generic
`SceneState::instances` path. No terrain shader, GPU kernel or parity entry is involved.

- Placement (`planetary_core::boulders`): a world-fixed 3D lattice per tier, hashed off the crater
  seed, so rocks do not move with the camera or the tiles. Two tiers: 0.15 to 1.2 m rocks within
  130 m of the eye, 1.2 to 9 m boulders within 1500 m (Pareto sizes). Each is put on the analytic
  terrain height and sunk by 0.3 of its radius. Sizes fade to zero over the outer third of the range
  (distance includes altitude). Sizes are re-baked only when the eye has moved a twelfth of the range, so
  the fade is stepwise; popping was not checked with a moving camera.
- Threading (`planetary-app`, `rocks.rs`): one `std::thread` per tier when the eye has moved a
  twelfth of the range; the frame only polls it. Measured about 16 ms and 28 ms of worker time for
  the two tiers. `settle_each_frame` joins, for deterministic renders.
- Look: three jagged flat-shaded shapes, square to the ground, albedo from the planet's grey
  palette. Rocks get no terrain cast shadow, so a rock on a slope facing away from the sun uses a
  copy of its mesh whose normals are the ground normal: no direct light, the same bounce as the
  ground. Otherwise lit rocks float on black slopes. At a 1 degree sun, rocks on barely lit ground
  show bright sun-facing faces; that is intended.
- Only the rocky airless archetype creates meshes, materials or instances.

Limits:
- Surface shadows are off by default (`--shadows` turns them on; not checked with rocks). Distant
  terrain never shadows a rock beyond the local slope test above.
- Height comes from the analytic terrain, not the drawn mesh, so a rock can sit slightly high or
  buried where a coarser level is drawn.
- No rocks above 1500 m altitude, so the standard review poses (2 km and up) and the goldens are
  unchanged. Review with `ARC_GEN_ALT_M` (3, 20, 200).
- No crater-rim ejecta fields or collision.

Small-crater clustering at low sun (seeds 1 to 4 terminator frames; seeds 1 and 3 also at 20 km): no
rows or regular grid. Touching pairs of similar size (seed 3) and overlapping clumps (seed 1) do
occur. The crater law is unchanged here; a minimum-spacing rule would be a separate change that
regenerates the rocky goldens.
