# Photographic texture sets

Scanned PBR materials for the village (v1.19, ADR-0114), all from [Poly Haven](https://polyhaven.com), released under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (see <https://polyhaven.com/license>: free for any use, redistribution allowed, attribution not required and given anyway). 1K versions, fetched with `scripts/fetch_polyhaven.py` through the public API (`https://api.polyhaven.com`) with the user agent `engine-asset-fetch/1.0`.

Each folder holds `albedo.jpg` (sRGB, quality 88), `normal.png` (OpenGL, +Y up; 512 px for the smooth surfaces, the plasters, timber, iron and ground, to keep the folder near 40 MB), `orm.jpg` (occlusion in R, roughness in G, metallic in B: Poly Haven's `arm` map), `height.jpg` (displacement; used for the crevice blend only, the lit path has no parallax) and `source.ron` (source URL, licence, author, retrieval date, library id and the scale the library states). `conventional-3d/tests/photo_sources.rs` checks all of it, including that every set is listed here.

Regenerate or add a set: `python scripts/fetch_polyhaven.py assets/photo <name>=<polyhaven id>`, then add a row below. The village falls back to its procedural maps for a surface whose set is missing and with `--procedural-textures`.

| Folder | Poly Haven id | Author | Retrieved |
|--------|---------------|--------|-----------|
| `bark_oak` | [bark_brown_02](https://polyhaven.com/a/bark_brown_02) | Rob Tuytel | 2026-12-15 |
| `bark_pine` | [pine_bark](https://polyhaven.com/a/pine_bark) | Dimitrios Savva | 2026-12-15 |
| `cobble_a` | [cobblestone_floor_08](https://polyhaven.com/a/cobblestone_floor_08) | Rob Tuytel | 2026-12-15 |
| `cobble_b` | [cobblestone_floor_04](https://polyhaven.com/a/cobblestone_floor_04) | Rob Tuytel | 2026-12-15 |
| `cobble_c` | [cobblestone_floor_01](https://polyhaven.com/a/cobblestone_floor_01) | Rob Tuytel | 2026-12-15 |
| `ground_dirt` | [forest_ground_04](https://polyhaven.com/a/forest_ground_04) | Rob Tuytel and Rico Cilliers | 2026-12-15 |
| `ground_moss` | [forrest_ground_01](https://polyhaven.com/a/forrest_ground_01) | Rob Tuytel | 2026-12-15 |
| `iron_rust` | [rusty_metal_04](https://polyhaven.com/a/rusty_metal_04) | Amal Kumar | 2026-12-15 |
| `plaster_beige` | [beige_wall_001](https://polyhaven.com/a/beige_wall_001) | Dimitrios Savva and Rico Cilliers | 2026-12-15 |
| `plaster_grey` | [grey_plaster](https://polyhaven.com/a/grey_plaster) | Rob Tuytel | 2026-12-15 |
| `plaster_ochre` | [yellow_plaster](https://polyhaven.com/a/yellow_plaster) | Rob Tuytel | 2026-12-15 |
| `plaster_rose` | [red_plaster_weathered](https://polyhaven.com/a/red_plaster_weathered) | Amal Kumar | 2026-12-15 |
| `plaster_white` | [white_stucco](https://polyhaven.com/a/white_stucco) | Amal Kumar | 2026-12-15 |
| `roof_clay` | [clay_roof_tiles_02](https://polyhaven.com/a/clay_roof_tiles_02) | Amal Kumar | 2026-12-15 |
| `roof_slate` | [roof_slates_03](https://polyhaven.com/a/roof_slates_03) | Rob Tuytel | 2026-12-15 |
| `roof_thatch` | [reed_roof_04](https://polyhaven.com/a/reed_roof_04) | Rob Tuytel | 2026-12-15 |
| `stone_ashlar` | [sandstone_blocks_05](https://polyhaven.com/a/sandstone_blocks_05) | Rob Tuytel | 2026-12-15 |
| `stone_old` | [old_stone_wall](https://polyhaven.com/a/old_stone_wall) | Charlotte Baglioni | 2026-12-15 |
| `stone_rustic` | [rustic_stone_wall](https://polyhaven.com/a/rustic_stone_wall) | Dimitrios Savva | 2026-12-15 |
| `timber_dark` | [wood_shutter](https://polyhaven.com/a/wood_shutter) | Dimitrios Savva | 2026-12-15 |
| `timber_planks` | [old_planks_02](https://polyhaven.com/a/old_planks_02) | Rob Tuytel | 2026-12-15 |
| `timber_rough` | [rough_wood](https://polyhaven.com/a/rough_wood) | Rob Tuytel | 2026-12-15 |
