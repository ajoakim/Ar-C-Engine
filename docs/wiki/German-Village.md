# German village demonstration (v1.17, overhauled in v1.18, photographic materials in v1.19, form and light in v1.20)

A small village at dusk, built to show the engine's pieces working together: a procedural building kit, the v1.16 foundations (scatter, level of detail, image-based lighting, glTF-style PBR materials, water), clustered point lights, the material state system (wet, snow, char), physics driven by a script and a scripted camera tour. It is an app, `apps/village-demo` (nothing may depend on it), and all geometry is generated in Rust: no modelling tool is needed.

![A narrow cobbled street at dusk](images/village/street.png)

v1.18 rebuilt the town to show the engine's materials, bump mapping and sky lighting: varied half-timbered, plastered and stone houses in rows around narrow cobbled streets, a clock gate, a market square, a stone bridge with twin gate towers over the river, vineyard terraces, a castle on the hill and real branching trees (ADR-0111, ADR-0112). It is meant to be comparable in kind to old-town photographs, not to match them; see the gaps below.

## What is in it

- A kit (`conventional_3d::kit`, ADR-0105): half-timbered houses with jetties, braces, shutters and lit windows, a church, a mill with a water wheel, a bridge, a well, a market stall, fences, lantern posts and a furnished tavern interior. A model is a set of meshes split by surface, so each surface gets its own PBR material.
- A layout on a height function (`world.rs`): a plateau with the square, a stream with a bridge and the mill, forests and meadow scattered with LOD, a ring of hills, a burnt barn on the edge.
- Light (ADR-0106): a low sun through the atmosphere, an environment for image-based lighting, froxel fog, cascaded shadows, lantern and window lights culled per cluster. In the tavern the sky's ambient fades out with the camera's depth indoors and the room is lit by a flickering fire and three lamps.
- Weather (ADR-0107): `--weather wet|snow`; the barn is charred through the same state library.
- A game room (ADR-0108): `tavern.rhai` sets a table with tankards and a skittles lane; a tankard is pushed off the table and shatters (ceramic `breakable`), the ball scatters the pins. The run replays bit for bit.
- Animation (ADR-0109): wheel, sign and chimney smoke from scene time.
- A tour (ADR-0110): `assets/tour.ron` keyframes along the streets, through the tavern door and back out to the mill; `--live` opens a window with a fly camera.

| | |
|---|---|
| ![Inside the tavern](images/village/interior.png) | ![The game room after the ball](images/village/game.png) |
| The hearth and lamps against the dusk | A shattered tankard and the scattered pins |
| ![The mill](images/village/mill.png) | ![Snow](images/village/square-snow.png) |
| The wheel dips into the stream | `--weather snow` |

## Weathered walls, meadow and forest (v1.25)

Wall weathering is a texture, not geometry (ADR-0136): each plaster photograph is baked into a lookup of a whole wall with damp and moss at the foot (more on a north wall), rain streaks, and plaster fallen to show brick, and a wall is mapped into it by its distance along the wall and its height over the ground, with an offset and a tone of its own for every building. The meadow has patches of lush and dry grass, tufts in three colours and clumps of wildflowers, and the tree crowns are darker inside and lighter at the rim, in groves of slightly different green (ADR-0137).

![A weathered wall](images/village/wall.png)
![The meadow](images/village/stream.png)

## Greener vegetation, long walls and the castle (v1.26)

Needle textures were twice too dark to be green under any light, so the firs are brighter and the meadow tint more saturated (ADR-0139); the wall bake is two periods wide, string courses are no longer weathered as walls, chimneys are sooted and the castle is drawn from a weathered stone bake (ADR-0138); the cumulus layer has a wind shear and darker bases.

![The castle](images/village/castle.png)
![The valley](images/village/aerial.png)

## Vines, castle foot and a second cloud deck (v1.27)

Vine rows are posts, wires and a hedge of leaf cards with grapes; the castle stands on a battered rough-stone footing with boulders instead of a pale slab; `CloudSettings::upper_deck` adds a higher deck of altocumulus over the cumulus (ADR-0140).

## Haze, castle outcrop and vineyard treads (v1.28)

The daylight sky boost no longer doubles the blue haze in front of the hills (`AtmosphereSettings::aerial_inscatter_gain`; the far forest turns from teal to green), the castle stands on a cut crag of stone ground and boulders of many shapes, and the vine rows follow every terrace with alpha-cut leaves, visible wires and grapes (`vineyard-close.png`; ADR-0141).

![The vineyard up close](images/village/vineyard-close.png)

## Photographic materials (v1.19)

v1.19 replaced the procedural maps with scanned CC0 texture sets from [Poly Haven](https://polyhaven.com) (16 sets at 1K in `assets/photo`, each with its licence, author, source and retrieval date; ADR-0114): cobbles, three weathered plasters tinted into the town palette, oak beams and planks, terracotta tiles, slate, reed, rough and dressed stone, rusty iron, moss and earth, oak bark. Textures repeat at their real size, every building gets its own phase of the pattern, dirt and moss are baked into the crevices of the cobbles and stone from the occlusion maps, and the picture gets ACES tone mapping with a little film grain and chromatic aberration (ADR-0115; `--grain`, `--aberration`, `--tonemap`). `--procedural-textures` draws the v1.18 maps again.

## Materials, bump mapping and sky (v1.18)

In v1.18 every surface had procedural albedo, normal, roughness and occlusion maps from one height field (`conventional_3d::texgen`, still the fallback). The left half of each picture is `--no-bump` (flat normals), the right half the normal maps.

![Cobbles with and without bump](images/village/bump-cobbles.png)
![Roof slate and tiles with and without bump](images/village/bump-roofs.png)
![Ashlar wall with and without bump](images/village/bump-wall.png)
![Dry and wet cobbles](images/village/wet-dry-cobbles.png)

The same street at sunrise, noon, golden hour and the blue hour (`--sun`, `--azimuth`): the atmosphere colours the sun, the sky and the haze, and image-based lighting tints the materials in shade.

![Four times of day](images/village/times-of-day.png)

| | |
|---|---|
| ![The market square](images/village/square.png) | ![The tavern front](images/village/tavern.png) |
| ![The river crossing](images/village/bridge.png) | ![The valley from above](images/village/aerial.png) |


## Form and light (v1.20)

v1.20 worked on the two things the reference photographs do better: the light and the form of the houses. All of it was judged by rendering the shots and reading them next to the photographs.

- **Cameras** (phase 107): every shot was re-aimed (the square no longer has a lamp post through the middle of the frame) and a test, `no_shot_has_a_prop_or_wall_in_front_of_the_lens`, keeps props and walls out of the lens.
- **Light** (ADR-0116): the default is the blue hour (`--sun -1.2`): a saturated blue sky, blue shade and warm lanterns and windows; the valley shots are rendered by day (`--sun 38`). The light on the surfaces is physical, the sky the camera sees is art-directed.
- **Plaster** (ADR-0117): desaturated, with damp blotches and rain streaks that still tile.
- **Form** (ADR-0118): windows are cut openings with reveals and recessed glass, dark windows have their shutters closed, rafter tails under the eaves, wires with lanterns across the streets, and houses lean, bow and sag by a seeded displacement.
- **Terrain** (phase 110): a Poly Haven meadow for the ground, denser grass and forest, less shore foam.
- **Not done in v1.20** (ADR-0119, mostly done in v1.21, below): parallax occlusion, depth of field, white clouds in the noon sky, the ruined abbey, a proper castle, curved streets, a real vineyard.

| | |
|---|---|
| ![The market square at the blue hour](images/village/square.png) | ![The west street at the blue hour](images/village/street.png) |
| ![The river crossing by day](images/village/bridge.png) | ![The valley from above by day](images/village/aerial.png) |

Remaining gaps against the reference photographs (v1.20, see the v1.21 section for what changed): the sky has no clouds, doors are flat leaves with no recess or steps, the walls have no placed grime or streaks under the windows, there is no parallax relief, depth of field or lens glare beyond bloom, streets are straight, the vineyard rows are dark boxes, the ground texture repeats visibly at distance, leaves are geometric cards and the forest is still less dense and darker than a photograph.

## Sky, depth and form (v1.21)

- **Clouds** (ADR-0122): the noon sky was empty because a ground scene stands at the pole of the cloud cover map, where the map holds one value. `CloudSettings::map_tilt_rad` tilts the map; the village uses 1.4 rad. The `sky` shot looks up from the river and shows them.
- **Wet cobbles** (ADR-0123): `--weather wet` makes the paving glossy so the sky probe shows in the stones.
- **Depth of field** (ADR-0124): a gather pass with a CPU twin; the shots focus on their target distance (`--dof`, 2 px at 720 lines).
- **Form** (ADR-0125): a castle with a curtain wall, towers, gatehouse and keep on a hill with a level crown, a ruined abbey on a terrace east of the town (shots `castle`, `abbey`, and the re-aimed `aerial`), a west street that bends, steeper roofs, deeper jetties, more dormers, oriels and chimneys.
- **Not done** (ADR-0126): parallax occlusion; reflections of buildings in the wet street (no screen-space reflections); pointed arches in the abbey; bends in the other streets.

## Run it

```sh
cargo run --release -p village-demo --bin village -- --shot all --out docs/images/village
# every picture of this page, including the comparisons:
python scripts/village_pictures.py docs/images/village
cargo run --release -p village-demo --bin village -- --tour apps/village-demo/assets/tour.ron --out target/tour
cargo run --release -p village-demo --bin village -- --live --tour apps/village-demo/assets/tour.ron
```

Every flag is in [docs/sdk-usage.md](../sdk-usage.md). Limits are in [docs/limitations.md](../limitations.md).
