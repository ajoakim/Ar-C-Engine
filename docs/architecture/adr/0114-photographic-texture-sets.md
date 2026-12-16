# ADR-0114: Photographic CC0 texture sets for the village

Status: accepted (Phases 103 and 104)

## Context

The v1.18 village is drawn with procedural maps (`texgen`). They read as clean, regular and cartoon-like next to photographs. The goal of v1.19 is photorealism, and real scanned surfaces carry what noise does not: irregular wear, colour drift, real roughness and relief.

## Decision

- Sets come only from libraries whose licence is CC0 and allows redistribution: Poly Haven (<https://polyhaven.com/license>) and ambientCG. v1.19 uses 22 Poly Haven sets at 1K: cobbles, plasters, timber, roof tiles, slates, reed, stone, rusty iron, ground and bark. `scripts/fetch_polyhaven.py` fetches them through the public API with a generic user agent and writes `assets/photo/<name>/{albedo.jpg, normal.png, orm.jpg, height.jpg, source.ron}`. The `source.ron` names the licence, URL, author and retrieval date; `conventional-3d/tests/photo_sources.rs` enforces it (CC0 only, a README row per set, 1K at most, under 45 MB in all).
- Albedo, occlusion-roughness-metallic and height are JPEG (quality 88 and 90, 4:4:4 for the packed map so its channels do not leak into each other); normals are PNG, taken as the OpenGL (+Y) variant so no convention conversion is needed, and 512 px for the smooth surfaces to fit the repository budget. Poly Haven's `arm` map is already the engine's R occlusion, G roughness, B metallic layout.
- `conventional_3d::photo_pack` loads a set and bakes dirt or moss into the crevices of the albedo from the occlusion and height maps (`blend_crevices`, CPU, at load).
- The village maps each kit surface to a set, a colour tint (the plaster palette tints a few neutral plasters), a repeat length and a normal strength (`look::photo`). The kit's UVs are metres over a tile size; each surface's UVs are scaled when its mesh is uploaded, so the photograph is repeated at its real size, and each building gets its own random UV phase so neighbours do not repeat each other's pattern. The terrain tile is rescaled the same way.
- `--procedural-textures` restores the v1.18 maps; a surface whose set is missing keeps its procedural maps.

## Not done

Parallax occlusion mapping in the lit path: `PbrMaterialDesc` has no height map and the lit shader has no height sample, so adding it means a new map slot, a shader change with a CPU twin and parity test and a pipeline-table change. The height map is used for the crevice blend only. Triplanar projection is not needed: the kit's UVs are already world-scale per face.

## Consequences

The repository grows by about 41 MB of media. Each surface uploads its own copy of its set's maps, so the village holds a few hundred MB of textures on the GPU. Several sets in the folder are not yet drawn (variants kept for the next palette pass); the sidecar test still covers them.
