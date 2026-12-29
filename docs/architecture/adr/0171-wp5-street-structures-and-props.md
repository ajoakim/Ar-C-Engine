# ADR-0171: WP5 street structures and props

Status: accepted (village redesign WP5; not yet wired into any scene, that is WP6)

## Decision
`kit::street` now builds its props and structures as real geometry (the old `kit::{props,
clutter,structures}` builders and the village that calls them are untouched):
- `wood`: barrel (24 gapped staves, recessed head, 4 iron hoops), slatted crate, hex-packed
  firewood with end grain, bench, hay bale (ridged section, end fans, thorn wisps, twine).
- `fountain`: stepped plinth, coped basin, 12-flute column, astragals, capital, upper bowl, spouts,
  rippled water. `bridge`/`arch`: arched spandrel wall with a voussoir ring and keystone, barrel
  vault soffit, cutwaters, parapets with coping, kerbs. `stairs`: dished treads with a nosing and
  cheek walls. `tower`: round tower (batter, slits, stepped corbels, slate cone), gate tower with a
  through-passage, town wall with quoined ends. `stall`: market stall with sagging striped canvas,
  goods and sacks; handcart with spoked wheels.
- `kerb`: kerb blocks and gutter along a street edge; street paving that ends exactly on the plaza
  boundary at the same height with world-space UVs and a 12 cm skirt, so no seam or gap.
- `dressing`: clustered props (1 to 3, against the facade, yawed with jitter, at least `MIN_APART`
  from each other) instead of a regular row on the centreline. `lamp_post` is WP3's lantern.
- `PropKind`, `Placed`, `StreetSpec` are unchanged.

## Notes
- Wood UVs run `u` along the grain (R16). `util::lathe` and `util::prism` are used instead of
  `revolve`, which shears UVs on bulged profiles.
- No `Water` surface exists: water is `Glass`. Goods use stand-in surfaces (apples `Cloth`, bread
  `Thatch`, cheese `PlasterOchre`, jugs `Ceramic`). A real `Water` surface is a future WP1 task.
- Gate and tower overlap WP2's hero scope; WP6 chooses which to use.
- Checks added: STAIRS (rise 14 to 18 cm, tread 28 to 34 cm) and BRIDGE (deck and spandrel have
  no see-through gaps). All subjects pass every registered rule.
- Close-ups: `tests/street_structures.rs` (ignored `render_wp5_closeups`, CPU rasteriser with WP1
  albedo by UV) writes `docs/village-redesign/img/wp5/`.
- Not built: well, jetty, quay, boat.
