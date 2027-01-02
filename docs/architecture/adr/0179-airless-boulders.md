# ADR-0179: boulders on rocky airless worlds

Status: accepted (implements option 1 of ADR-0177)

Decision: instanced rock meshes placed on the CPU, drawn through the existing generic
`SceneState::instances` path. No terrain shader, GPU kernel or parity entry is involved.

- Placement (`planetary_core::boulders`): a world-fixed 3D lattice per tier, hashed off the crater
  seed, so rocks do not move with the camera or the tiles. Two tiers: 0.15 to 1.2 m rocks within
  130 m of the eye, 1.2 to 9 m boulders within 1500 m (Pareto sizes). Each is put on the analytic
  terrain height and sunk by 0.3 of its radius. Sizes fade to zero over the outer third of the range
  (distance includes altitude), so nothing pops.
- Threading (`planetary-app`, `rocks.rs`): one `std::thread` per tier when the eye has moved a
  twelfth of the range; the frame only polls it. Measured about 16 ms and 28 ms of worker time for
  the two tiers. `settle_each_frame` joins, for deterministic renders.
- Look: three jagged flat-shaded shapes, albedo taken from the planet's grey palette. The engine
  has no terrain cast shadows, so a rock on ground whose slope faces away from the sun gets a
  6 per cent albedo material; otherwise lit rocks float on black slopes.
- Only the rocky airless archetype creates meshes, materials or instances.

Limits:
- Rocks cast shadows only with `--shadows`, and are not shadowed by distant terrain (only the local
  slope test above).
- Height comes from the analytic terrain, not the drawn mesh, so a rock can sit slightly high or
  buried where a coarser level is drawn.
- No rocks above 1500 m altitude, so the standard review poses (2 km and up) and the goldens are
  unchanged. Review with `ARC_GEN_ALT_M` (3, 20, 200).
- No crater-rim ejecta fields or collision.

Small-crater clustering at low sun was checked (seeds 1 to 4, before frames): craters form random
clumps, with no rows or equal-diameter pairs, so the crater law is unchanged.
