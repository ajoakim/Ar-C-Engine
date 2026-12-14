# ADR-0100: Mesh level of detail

Status: accepted (Phase 84, LOD-01..03)

## Context

A forest of a few thousand trees at 300 triangles each is 1 M triangles before grass. Far trees cover a handful of pixels. The engine had terrain LOD (ADR-0010, ADR-0014) but no way to give an ordinary mesh coarser versions and no rule to pick one.

## Decision

`conventional-3d::mesh_lod`, CPU, deterministic, no GPU type, drawing through the existing instance batches.

- **Simplification by vertex clustering.** A regular grid over the mesh bounds; each occupied cell keeps the one original vertex nearest the cell's centroid; triangles whose corners fall in fewer than three cells are dropped, and a triangle seen twice with the same winding is kept once (the reverse winding is a back face and stays, so double-sided blades survive). `simplify(mesh, ratio)` binary-searches the finest grid whose triangle count fits the ratio. Keeping original vertices (instead of averaging) keeps every position, normal and uv authored, so a palette uv never blends across bark and leaf and no normal needs renormalising; the cost is a coarser silhouette than quadric edge collapse gives.
- **Error is measured.** The largest distance any source vertex moved is stored as the level's `error` (object units). It is at most the cell diagonal; a test checks the bound and that error grows with coarseness. Quadric edge collapse was not chosen: it needs an edge-adjacency structure and a heap, and the foliage and props this phase serves tolerate a few pixels of silhouette error.
- **Selection.** Projected error `error * scale * pixels_per_metre / distance` against a pixel threshold; the coarsest level under the threshold wins. A hysteresis band of plus or minus a fraction of the threshold keeps the previous level while it lies inside the band, so an object whose distance oscillates does not flicker (a test walks the switch distance plus and minus 8 percent: no change with the band, more than 20 changes without it).
- **Instances.** `LodBatch` holds the levels, the items and a per-instance previous level; `select(camera, view)` splits the items into plain `InstanceBatch`es, one per used level, so the renderer, the GPU cull and the counters are unchanged. A level with no instance makes no bucket (the 256-bucket limit is not reached: at most 8 levels per batch).
- **Result.** The meadow of Phase 83 draws 8 buckets instead of 4, about half the triangles of the full-detail scene with a 6 px threshold, and the picture differs by more than 40 in 0.4 percent of the channels (test `level_of_detail_draws_fewer_triangles_and_the_picture_stays_close`, hardware and software adapters; `docs/images/meadow-lod.png`).

## Not done

- Cross-fade or dithered transitions between levels: a level change is a pop, kept small by the pixel threshold and the band.
- Cluster or Nanite-style geometry (backlog 999.11), meshopt and edge-collapse simplification, and simplification that preserves UV seams or skinning weights.
- LOD for items drawn one by one (`RenderItem`): only instance batches; an app can call `select_level` itself.
- Offline cooking of levels (the content pipeline phase records where a cooked file would go); levels are built at load.

## Consequences

Vertex clustering can fold thin parts (a trunk of one cell) into a point; the triangle drop then removes the part, which is why trees keep their level 1 above 50 percent and the test checks the crown height survives. A grid chosen by the bounds treats a tall thin object (a tree) as cells longer along y; the binary search still lands on a valid ratio.
