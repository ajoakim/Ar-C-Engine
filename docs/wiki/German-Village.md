# German village demonstration (v1.17, overhauled in v1.18, photographic materials in v1.19)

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

Remaining gaps against the reference photographs: window openings are painted, leaves are geometric cards (no alpha cut-out, conifer needles are still procedural), streets are straight, there is no ruined abbey, the forest is thinner and darker than a photograph, there is no parallax relief or depth of field, and the geometry is plainer than real buildings (no dirt streaks, drainage, cables or signs of use). The v1.19 audit lists the differences in detail.

## Run it

```sh
cargo run --release -p village-demo --bin village -- --shot all --out docs/images/village
# every picture of this page, including the comparisons:
python scripts/village_pictures.py docs/images/village
cargo run --release -p village-demo --bin village -- --tour apps/village-demo/assets/tour.ron --out target/tour
cargo run --release -p village-demo --bin village -- --live --tour apps/village-demo/assets/tour.ron
```

Every flag is in [docs/sdk-usage.md](../sdk-usage.md). Limits are in [docs/limitations.md](../limitations.md).
