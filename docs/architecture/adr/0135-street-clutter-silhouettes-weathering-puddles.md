# ADR-0135: Street clutter, house silhouettes, weathering and puddles

Status: accepted (v1.24)

## Context

After v1.23 the village still read as clean prisms on an empty street: every house came from one generator with a uniform storey height, a centred ridge and a plain footprint, the cobbles carried only pots and lamps, the walls were clean apart from a damp band, and wet weather glossed the whole paving evenly so nothing read as standing water.

## Decision

- Clutter is generated in the kit (`kit/clutter.rs`): hand carts, stacks of crates, barrel stacks, sack heaps, firewood, hay, market stalls with striped scalloped awnings, sign posts, banners, washing lines and pennant lines. Everything is built from the existing mesh builder and is deterministic in its arguments; `kit::ragged_patch` makes a thin irregular-edged patch used by puddles and wall weathering. New surfaces: `CanvasBlue`, `CanvasWhite`, `CanvasYellow` (flat cloth colours; sacks reuse the straw weave of `Thatch`), `PlasterMoss`, `Stain`, `Brick`, `Puddle`.
- The village places it in `world::clutter(density, eye, dir)`: candidate slots every 1.7 to 3.2 m along both edges of every town street, a slot keeps its place and kind whatever the density (a lower density is a subset), the offset comes from the real house front found by a ray (so a setback house gets its clutter at its own wall), and the piece moves one or two steps inward where pots and lamps line the wall. Nothing stands inside a building, in the water, on a lamp, pot, table or crate. Stalls and a well stand on the square. `world::lines` hangs washing and bunting between facades that really face each other and banners on poles from facades. `--props <0..1>` (default 1) sets the density. The pieces are merged into the existing per-surface static meshes (no extra draw per piece), not GPU-instanced: each is placed once at build time.
- The first view of a camera must stay clear: `world::blocks_view` removes clutter within 1.5 m of the lens and inside a 26 degree cone up to 8 m ahead (the existing lens test now asks for the props of each shot's own eye and direction), so a cart no longer fills the first frame.
- House silhouettes (`TownSpec`): per-house ground and storey heights (2.75 to 3.45 m and 2.35 to 3.0 m), eave overhang (0.34 to 0.74 m), a ridge shifted off the middle (`skew`, up to half a metre: one long and one short slope, an asymmetric gable on gable-front houses), a gabled cross-wing at the front on one side with the main body stepped back behind it (an L-shaped footprint at the same footprint size, so rows and streets are unchanged), a lean-to shed against the back wall, shed dormers beside gabled ones, brick and stone chimneys with an occasional pair, thatch among the roof coverings and more stone-ground houses. The warp (lean, bow, sag) is applied once to the finished composite.
- Weathering (`weather` in the wall builder): per wall, thin ragged patches placed by height and a per-house wear factor (no orientation input, and no per-building albedo): moss at the foot of ground storeys, soot and rain stain from the eaves, and on plain plaster a hole where the plaster has fallen and the brick shows (with a damp rim). Nothing covers a window or door span. A third of plastered ground floors stand on a stone footing instead of a damp band. Mixed materials within a facade are therefore timber frame, plaster, stone footing, brick patches and thatch, slate or tile roofs.
- Puddles (`world::puddles`, drawn only in the wet state): level ragged mirrors above the highest ground under them, dark base colour and roughness 0.04 so the screen-space reflections and the sky probe show the buildings and sky in them.

## Consequences

- No shader changed, so there is no new CPU twin or parity row; everything is geometry and material colour.
- Weathering patches are geometry (about 1 to 2.5 cm proud of the wall), not texture: edges are crisp, and they do not follow the plaster photograph. They are also subtle on low-wear houses.
- Clutter has no animation and no figures (no villagers were added); washing and pennants hang still.
- Puddles are flat plates above the paving with a few centimetres of lift (the paving is a linear ribbon between its edge heights; the puddle level is the highest ground under it plus 8.5 cm rather than the exact ribbon height, and there is no roughness mask on the cobble texture), so a puddle seen edge-on shows a sliver.
- Seven more surfaces (37 in all) and their GPU material copies.
