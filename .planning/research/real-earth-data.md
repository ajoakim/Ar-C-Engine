# Real Earth Data: Datasets, Licences and Pipeline Design

Status: research, 2026-11-28. Companion to draft ADR-0021 (`docs/architecture/adr/0021-dataset-backed-planets.md`).
Scope: research and design only. No engine code is changed by this document.

Convention: "(V)" = verified by reading the cited page or document on 2026-11-28. "(U)" = unverified: from memory, computed by the author, or only seen in a search snippet. Every (U) item must be re-checked before it drives a decision.

Goal: a planet that is as close to the real Earth as practical (real elevation and bathymetry, coastlines, land-cover colour, ice, later drainage), streamed through the same LOD and streaming path as generated terrain. Procedural generation stays for fictional planets.

## 1. Constraints taken from the existing code

These facts decide most of the design (see ADR-0008, 0010, 0011, 0012, 0014, 0020).

- **Deterministic path is trig-free.** ADR-0008 bans `sin`, `cos`, `atan2`, `asin`, `pow` and friends on hashed/deterministic paths. Direction to cube-face (u, v) is division only; hex projection is exact-op (ADR-0011). Direction to latitude/longitude needs `asin`/`atan2`. Therefore the runtime must not index an equirectangular grid directly. Reprojection from lat/lon to the engine's cells belongs to the offline bake tool, and the runtime pyramid must be cube-face aligned.
- **`PlanetTerrain` is a concrete struct** (`planetary-core/src/terrain.rs`) threaded through `Topology::build_mesh`, `LodModel::from_terrain`, `border_normal_*` and `patch_samples`. It is built in `planetary-terrain/src/system.rs` from `cfg.terrain: TerrainParams`, and the app picks a generator with `TerrainParams::default()/demo_v2()/demo_v3()` (`planetary-app/src/lib.rs`). The point query is `PlanetTerrain::sample(d: DVec3) -> TerrainSample { height, mask }`.
- **Heights are floored at `sea_level`** (`compose*` use `.max(p.sea_level)`, default sea level -200 m). Water is a flat surface drawn as palette column 0. `max_relief()` bounds `uv.x = (h - sea) / (max_relief - sea)` for the palette column. Real data spans about -10.9 km to +8.8 km, and has land below sea level (see 5.4).
- **Streaming is worker-produced payloads.** `CellSource::produce` calls `Topology::build_mesh` on a worker thread and returns a v4 cell payload (52-byte vertices; header carries `height_min/max`). The frame path never blocks (ADR-0008). A cell's payload is built from `height_at_dir(d)` at its vertex directions. So the dataset can be read on the worker thread, never on the render thread.
- **LOD bounds.** `uploader.rs` takes `HeightRange` from the measured payload `height_min/max`; unmeshed descendants are bounded by the nearest resident ancestor's range widened by `LodModel::residual(level)` (ADR-0012). `LodModel::from_terrain` derives analytic residuals from generator amplitudes (ADR-0020 item 4).
- **Shared-border sampling and skirts (ADR-0010), geomorph (ADR-0014).** Border vertices are sampled by a face-independent function of direction so neighbouring cells agree.
- **Vertex layout is fixed** (v4, 52 bytes; surface attribute is `uv = (palette column, ramp row)`). A generic `VertexLayout` change was explicitly deferred in ADR-0020.
- **Mesh resolution.** ADR-0020 quotes mesh spacings of 1.2 km (hex L8), 300 m (cube L10); spacing halves per level. Default max level 16.
- **Repository licence** is `MIT OR Apache-2.0` (workspace `Cargo.toml`, `LICENSE-MIT`, `LICENSE-APACHE`). `unsafe_code = "forbid"`. Rust is the only implementation language.
- **Core independence.** Nothing here may touch `engine-*` crates; everything lives in `extensions/planetary/` and tools.

## 2. Candidate datasets

### 2.1 Global elevation plus bathymetry

| Dataset | What | Native resolution | Format | Size (global) | Licence / terms | Redistribute derived tiles in repo? |
|---|---|---|---|---|---|---|
| **GEBCO_2026 grid** | Global topography + bathymetry; two variants: ice-surface and sub-ice. TID grid tells which cells are measured vs interpolated | 15 arc-second (about 460 m at equator) | netCDF, GeoTIFF, Esri ASCII | GeoTIFF zip 4.0 GB (7.2 GB uncompressed) for ice surface, 4.1 GB (7.2 GB) sub-ice; TID 92 MB zip (V) | Public domain, free use, including commercial; must credit the source and not imply GEBCO/IHO/IOC endorsement; not for navigation (V, GEBCO terms page fetched for the 2024 grid; 2026 page links the same terms) | Yes, with credit. Keep a NOTICE entry. |
| **NOAA ETOPO 2022** | Global relief, ice-surface and bedrock variants; geoid layer; per-cell source-ID layer | 15, 30, 60 arc-second (V) | GeoTIFF, NetCDF (V). 15 s: 288 tiles of 15x15 degrees; 30 s and 60 s: single global file (V) | Not stated on the pages read. Computed (U): 60 s = 21600 x 10800 cells, 30 s = 43200 x 21600, 15 s = 86400 x 43200; at 4 bytes per cell about 0.9 GB, 3.7 GB, 15 GB uncompressed, if the files are float32 (U; GEBCO int16 is half this) | "freely available to use for all private, academic, or commercial purposes" (V, ETOPO 2022 user guide section 4); data.gov catalogue lists CC0 1.0 (V). Cite DOI 10.25921/fd45-gt74. Vertical datum EGM2008 geoid; WGS84 geographic (V) | Yes, with citation. Caveat: ETOPO 2022 merges many sources including Copernicus and FABDEM land data (V, user guide source table); FABDEM is CC BY-NC-SA 4.0 upstream (see 2.2). NOAA states free use of ETOPO itself, but the upstream tension is not resolved by the guide (U): see user question 5. |
| Others (not recommended first) | SRTM15+ (about 450 m, Scripps, academic), Global Multi-Resolution Topography synthesis | | | | Not checked | (U) |

Notes
- GEBCO is a compilation: only a minority of the ocean is surveyed at 15 arc-seconds; the rest is interpolated from satellite gravity. The TID grid is the honest measure of "real" detail (U on the share). Deep ocean at finer than about 450 m is therefore invented by interpolation; baking it finer adds nothing.
- Both products are referenced to a geoid (EGM2008), not to a sphere (V for ETOPO). See decision D3 in the ADR.
- URL stability: GEBCO downloads are on `dap.ceda.ac.uk` (V, see 2.6); ETOPO on `ngdc.noaa.gov` (V). NCEI is migrating to the cloud and warns of temporary access delays (V). The bake tool must therefore pin by checksum and support a user-supplied local file, not only the URL.

### 2.2 Land elevation at higher resolution

| Dataset | What | Native | Coverage | Licence (as found) | Ship derived tiles? |
|---|---|---|---|---|---|
| **Copernicus DEM GLO-30** | Digital surface model (includes trees and buildings), TanDEM-X derived | 1 arc-second (about 30 m); GLO-90 is 3 arc-second | Land only; some tiles unreleased for some countries (V, AWS registry); ocean has no tiles (V) | Licence read in full (V): Article 4 grants reproduction, distribution, communication to the public, adaptation and combination. Article 6: distributing requires the notice "(c) DLR e.V. 2010-2014 and (c) Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all rights reserved"; adapted or modified data requires the notice starting "produced using Copernicus WorldDEM-30 ..."; distributors must add "The organisations in charge of the Copernicus programme by law or by delegation do not incur any liability for any use of the Copernicus WorldDEM-30"; subsequent users who receive a redistribution must be bound by the same obligations (6(e)); no implication of endorsement; IPR stays with the provider (Art. 9). | Conditionally. Allowed, but it is not a permissive-licence grant: the downstream obligations flow with the data and it cannot be relicensed MIT/Apache. If shipped it must be a separate data pack with its own notice file. Default: build locally, do not ship. |
| **NASADEM** (SRTM reprocessed) | DSM, SRTM-based with void filling | 1 arc-second | 60N to 56S (U) | NASA LP DAAC: no restrictions on reuse, sale or redistribution (U: seen via a NOAA InPort quote of LP DAAC policy; confirm on earthdata.nasa.gov data use policy). Cite the DOI | Probably yes (public domain class). Verify first. |
| SRTM 1 arc-second | Original DSM | 30 m | 60N to 56S (U) | Public domain US-government data (U) | As NASADEM; NASADEM supersedes it |
| **FABDEM** | Forest and building removed Copernicus DEM (a true terrain model, which looks better) | 1 arc-second | Land | CC BY-NC-SA 4.0 (V via Fathom page and secondary pages; metadata of one mirror disagrees (V)); commercial licence available from the developers | NO. Non-commercial and share-alike are incompatible with a MIT/Apache repo that wants open use. Exclude from shipped set. A user may bake it locally for private use. |
| **ALOS AW3D30** | DSM from stereo imagery | 1 arc-second | Near-global | JAXA terms page: free for commercial and non-commercial use under its "Terms of Use", citation required (V via search snippets, terms text itself not read) | Unknown until the terms text is read (U). Treat as build-locally. |
| ASTER GDEM v3 | DSM, noisy | 1 arc-second | 83N to 83S (U) | NASA/METI, open (U) | Not recommended: noisier than the others |
| GEBCO / ETOPO over land | Both embed land DEMs | 450 m | Global | see 2.1 | Yes (the coarse land base) |

Important: Copernicus, NASADEM and ASTER are surface models (canopy and buildings) and not bare earth. For a planet-scale look this matters only below about 100 m spacing. For a clean look prefer a bare-earth source if ever available under a usable licence.

### 2.3 Land cover and colour

| Dataset | What | Native | Licence | Ship derived? |
|---|---|---|---|---|
| **NASA Blue Marble Next Generation** (Visible Earth / Earth Observatory) | Monthly cloud-free true-colour mosaic (2004), also versions with topography and bathymetry shading (those have baked shading: avoid) | 500 m (21600 x 21600 per tile, 8 tiles), 2 km (21600 x 10800), 8 km (5400 x 2700) (V from NASA pages, via search) | NASA imagery; the pages request credit "NASA Earth Observatory"; data courtesy Reto Stockli, NASA/GSFC (V). Full media-use terms page not read (U) | Probably yes with credit (U). Use the plain (unshaded) base so the engine lights it itself. |
| **ESA WorldCover 2021 (v200)** | 11-class land cover map (tree cover, shrub, grass, crop, built-up, bare, snow/ice, water, wetland, mangroves, moss) plus quality layer | 10 m; 3 x 3 degree COG tiles, 2651 tiles (V) | CC BY 4.0 (V via CEOS and Earth Engine pages) | Yes, with attribution. About 124 GB for the whole set (V via Zenodo listing, snapshots disagree): the bake tool must stream and downsample, not keep it. Does not cover Antarctica (U) |
| **MODIS MCD12Q1 v6.1** | Yearly land cover, five schemes including IGBP | 500 m | Openly shared without restriction under NASA EOSDIS data policy; citation expected (V via LP DAAC record snippet) | Yes. Good coarse global land cover for the first colour slice. |
| Copernicus CGLS-LC100 | Land cover | 100 m | Free and open under the Copernicus Global Land licence (V via snippet; text not read) | Probably; read first (U) |
| **Natural Earth rasters** (NE1, HYP, ocean bathymetry) | Stylised shaded relief with land-cover tint | 1:10m scale (about 21600 x 10800) (U) | Public domain (V) | Yes. Stylised, so a fallback only. |

### 2.4 Coastlines, borders, lakes, rivers (vector)

| Dataset | What | Licence | Ship? |
|---|---|---|---|
| **Natural Earth** vectors (coast, land, ocean, lakes, rivers, admin-0/1) | 1:10m / 1:50m / 1:110m | Public domain, no credit required; one caveat: some third-party data was licensed to Natural Earth "for the sole purpose of creating a world base map"; names from Wikidata are CC0 (V, naturalearthdata.com terms of use) | Yes. Read the caveat for the individual layers used before shipping derived rasters. |
| **HydroSHEDS / HydroRIVERS** | River network, basins, flow accumulation | Conflicting: v2 core products are CC BY 4.0 (V via HydroSHEDS page snippet); older v1 records show CC BY-NC 3.0 (V via Stanford catalogue record). HydroRIVERS "same licence as the HydroSHEDS core products" (V) | Only after confirming the exact product and version. If it is v1 (non-commercial): build locally only. |
| **GSHHG** | Shoreline polygons, 5 resolutions, rivers, borders | GNU LGPL v3 or earlier (V via README snippet) | Build locally or avoid. Data under LGPL is awkward to combine with MIT/Apache; Natural Earth covers the need. |
| **OpenStreetMap** derived (coastline, water, anything) | | ODbL: share-alike and attribution on databases and derived databases | FLAG: do not use in the shipped set. If a user wants it, a local bake with their own acceptance of ODbL only. |
| JRC Global Surface Water | Water occurrence | Free and open under Copernicus policy (U) | Candidate for lakes later; verify |

### 2.5 Verdict on redistribution and licence compatibility

The repository is `MIT OR Apache-2.0`. Data licences are separate from code licences. The rule proposed in ADR-0021:

1. Never commit global or regional tile packs to the git repository (size), regardless of licence. Commit only tiny golden fixtures (a few KB) from public-domain sources.
2. A `THIRD_PARTY_DATA.md` (and a per-bake `ATTRIBUTION.txt` written next to the cache and shown by the app) lists dataset, version, DOI, licence and required credit text.
3. Classes:
   - **Safe to ship derived tiles with attribution:** GEBCO (public domain), ETOPO 2022 (free use; see upstream caveat), Natural Earth (public domain), MODIS MCD12Q1 (open), NASA Blue Marble (credit), ESA WorldCover (CC BY 4.0).
   - **Ship only as a separate data pack with its own notice and flow-down terms:** Copernicus GLO-30 (Articles 6(c) and 6(e)).
   - **Build locally only, never ship:** FABDEM (CC BY-NC-SA), anything ODbL (OSM), GSHHG (LGPL), HydroSHEDS v1 (non-commercial), AW3D30 until its terms are read.
4. The default distribution story for the first milestones is "the user runs the bake tool, which downloads from the original publisher with checksum verification". That sidesteps redistribution entirely and keeps the repo small. A published data pack is an optional later step for sources in the first class.

### 2.6 Recommended sets

**Minimal licence-safe starting set (first slice)**
- Heights and bathymetry: ETOPO 2022 60 arc-second ice-surface GeoTIFF (single global file, about 1.85 km), or GEBCO_2026 sub-ice/ice-surface GeoTIFF if the upstream caveat on ETOPO is judged unacceptable. Both public.
  - ETOPO 60 s: https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/60s/60s_surface_elev_gtif/ETOPO_2022_v1_60s_N90W180_surface.tif (V, URL listed on NCEI product page)
  - ETOPO 30 s: https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/30s/30s_surface_elev_gtif/ETOPO_2022_v1_30s_N90W180_surface.tif (V)
  - GEBCO_2026 ice-surface GeoTIFF: https://dap.ceda.ac.uk/bodc/gebco/global/gebco_2026/ice_surface_elevation/geotiff/gebco_2026_geotiff.zip?download=1 (V)
- Colour: NASA Blue Marble Next Generation plain base image, 2 km (21600 x 10800), one month (see user question 8). Downloaded from Visible Earth: https://visibleearth.nasa.gov (page for BMNG) (U for the exact file URL: confirm during plan 14-01).
- Coast/water mask: derived from heights (ocean = connected below-sea-level region reachable from a seed ocean cell), refined later by Natural Earth.

**Stretch set**
- GEBCO_2026 15 s for ocean and for global land to 460 m.
- Copernicus GLO-30 (or NASADEM) for land from 250 m down to 90 m and 30 m, built locally.
- ESA WorldCover and MCD12Q1 for land cover and ice; Natural Earth lakes/coast refinement; HydroRIVERS (after licence check) for rivers.

Sources and access date 2026-11-28
- GEBCO gridded bathymetry data: https://www.gebco.net/data-products/gridded-bathymetry-data (V). Terms: https://www.gebco.net/data-products-gridded-bathymetry-data/gebco2024-grid (V, 2024 grid text).
- NOAA ETOPO: https://www.ncei.noaa.gov/products/etopo-global-relief-model (V); user guide https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/docs/1.2%20ETOPO%202022%20User%20Guide.pdf (V, read locally); catalogue https://catalog.data.gov/dataset/etopo-2022-15-arc-second-global-relief-model (V).
- Copernicus DEM licence: https://documentation.dataspace.copernicus.eu/APIs/SentinelHub/Data/DEM/resources/license/License-COPDEM-30.pdf (V, read in full); data space page https://dataspace.copernicus.eu/explore-data/data-collections/copernicus-contributing-missions/collections-description/COP-DEM (V); AWS registry https://registry.opendata.aws/copernicus-dem/ (V; buckets `copernicus-dem-30m`, `copernicus-dem-90m`, region eu-central-1, Cloud Optimized GeoTIFF).
- FABDEM: https://www.fathom.global/insight/fabdem-download/ (V via search).
- AW3D30: https://www.eorc.jaxa.jp/ALOS/en/dataset/aw3d30/ (terms text not read, U).
- NASA data use policy: https://www.earthdata.nasa.gov/learn/use-data/data-use-policy (U, seen in search only).
- Blue Marble NG: https://svs.gsfc.nasa.gov/12564/ and https://earthobservatory.nasa.gov/features/BlueMarble/BlueMarble.php (V via search).
- ESA WorldCover: https://worldcover2021.esa.int/download, https://zenodo.org/records/7254221 (V via search).
- MCD12Q1: https://www.earthdata.nasa.gov/data/catalog/lpcloud-mcd12q1-061-0 (V via search).
- Natural Earth terms: https://www.naturalearthdata.com/about/terms-of-use/ (V).
- HydroSHEDS terms: https://hydrosheds.org/terms-of-use (U, not read; search showed the v1/v2 conflict). GSHHG: https://www.soest.hawaii.edu/pwessel/gshhg (V via search).

## 3. Design

### 3.1 The reprojection decision (stated first because everything follows)

Options weighed:

1. **Equirectangular pyramid, runtime converts direction to lat/lon.** Rejected. Needs `asin`/`atan2` on the runtime sampling path, which ADR-0008 bans for determinism; polar rows waste samples; the pyramid would not line up with either topology.
2. **Hex-cell-aligned pyramid.** Rejected. Hex edge children have two parents (ADR-0011), pentagons are special, and the aperture-4 half-cell hierarchy has no clean rectangular tile. Tile addressing would be awkward and the pyramid would not serve the cube topology.
3. **Cube-face quadtree pyramid, aligned with the existing `PatchId` (face, level, x, y).** Chosen. Direction to (face, u, v) is division only. One pyramid serves both topologies: the cube topology maps a patch to exactly one tile region; the hex topology (which already samples by direction through `height_at_dir`) samples the pyramid at arbitrary directions by interpolation. Reprojection from lat/lon happens once in the bake tool, which may use libm trig freely because its output is quantised data that is then pinned by checksum.

Consequence: a hex mesh vertex reads from the pyramid by direction. Hex and cube therefore see the same Earth, and hex edge-children two-parent issues never touch the tile layout.

### 3.2 Height source abstraction (planetary extension only)

Smallest blast radius: keep `PlanetTerrain` concrete and make its inside an enum.

- New small trait in `planetary-core` (not in `engine-*`):
  `HeightProvider: Send + Sync` with `fn sample(&self, d: DVec3, spacing: f64) -> DatasetSample` (height, surface class, optional colour, roughness) and `fn cell_range(&self, ...) -> Option<HeightRange>` (see 3.6). `spacing` is the vertex spacing of the requesting mesh level in metres.
- `PlanetTerrain` holds `enum Source { Procedural(LayerStack, ...), Dataset(Arc<dyn HeightProvider>, DatasetDetail) }`. Every existing call site keeps its signature: `sample`, `height_at_dir`, `surface_point`, `patch_samples`, `border_normal_*`.
- The implementation (file format, reader, tile cache, bilinear/bicubic fetch) lives in a new crate `extensions/planetary/planetary-dataset`. It depends on `planetary-core` (for the cube mapping and `HeightProvider`), `glam`, `thiserror` and a small decompressor; no wgpu, no winit.
- Config: `TerrainConfig` gains `source: TerrainSourceConfig { Procedural(TerrainParams), Dataset { cache_dir, detail, relief } }`. App flag `--planet earth:<cache_dir>` next to `--generator`.
- Dataset arm values returned:
  - `height`: metres above the reference sphere, see 3.8 for the ocean rule and the datum.
  - `TerrainSample.mask` (today the dryness field feeding `climate_moisture`): for datasets replaced by a land-cover-derived wetness; the dataset arm carries its own colour path (3.7) and does not call `climate_moisture`.
  - `max_relief()` returns the dataset's measured maximum plus detail amplitude; `sea_level` is 0.
- CPU remains the truth for collision: the same provider is called by the future collider with the same spacing rule (finest baked level plus detail), so the visible surface and the physics surface are the same function.

### 3.3 Pyramid layout

- Six faces, quadtree. Sample lattice: vertex-registered, with a tile of `T = 256` intervals, so 257 x 257 nodes, edge nodes shared with neighbours (this matches the engine's N+1 shared-border convention of ADR-0010). Tile identity is the cube `PatchId` at tile level `t`; sample level `k = t + 8` (spacing = face angle / 2^k).
- Why 256: a tile is 132 KB raw int16, typically 40 to 80 KB compressed (U); one disk read per tile; 16 x 16 mesh cells per tile edge when the mesh patch has n = 16 cells (mesh level L reads sample level k = L + 4). The mesh patch size is independent of tile size.
- Equal-angle versus tangent mapping: follow whatever `planetary-core/src/mapping.rs` uses for `vertex_dir`, so tile nodes coincide with cube mesh vertices exactly (U: confirm in plan 14-01).
- Face seams: nodes on face edges are baked once from direction and copied to both faces, so heights agree bit for bit.
- Sparse: tiles whose cells are all constant (open ocean deeper than the native resolution can tell, ice sheet interior) may be stored as a flag plus one value. Fine levels exist only where the source has detail (land); the ocean pyramid stops at about 460 m native spacing.

### 3.4 Sample format and layers

Separate layers per tile, each its own array, so they can stop at different levels:

| Layer | Format | Notes |
|---|---|---|
| height | int16 metres, 1 m step | Covers -32768..32767. Real range fits. Predictor (horizontal delta) then LZ4 or zstd. Dequantisation gives 1 m quantisation; at 1 m the error is far below mesh geometric error except at the finest levels, where detail noise dominates anyway. Normals are derived from height at runtime as today (ADR-0020), never stored. |
| surface class | u8 | Ocean, inland water, ice, bare, grass, shrub, forest, crop, urban, wetland, snow. Source: MODIS then WorldCover. |
| colour | RGB8 | From Blue Marble (coarse) and later from classes. Stored at coarser level than height. |
| roughness | u8 | Local residual standard deviation, used to scale detail noise (3.5). |
| depth tint | derived from height | Not stored. |

Index (one file, memory-mapped or read whole): header (magic, format version, bake manifest hash, radius, datum flag), per level a sorted table of (PatchId raw u64, file offset u64, byte length u32, min i16, max i16, flags u8, mip-error u16). Binary search by id. Tiles live in a few pack files (for example one per face and level range) to avoid millions of loose files. Index size at 90 m is of the order of tens of MB (U, computed from tile count below).

### 3.5 Resolution and resampling rules (aliasing and cracks)

- Bake: finest level samples each node from the source with an area-weighted filter whose footprint equals the node spacing (box or Lanczos on the source grid); upsampling beyond source resolution uses bicubic. Coarser levels are built from the next finer level with a separable 4-tap low-pass (1 3 3 1)/8 then 2x decimation, not plain subsampling, so each level is band-limited to its own spacing.
- Runtime fetch: the level used by a mesh of level L is a pure function of L (`k = L + log2(n)`, for hex via a fixed table), never of what is resident. Reading depends on content only, so the result is reproducible and independent of cache state.
- Interpolation: bilinear within a tile; Catmull-Rom (bicubic) for the finest data when oversampling, uses `+ - * /` only.
- Cracks: at a border between a mesh at level L and a neighbour at L+1, the two sample different pyramid levels, so border heights differ slightly. This is the same class of error the skirts and 2:1 balance already absorb (ADR-0010), and geomorph (ADR-0014) blends toward the parent. To keep it bounded and measurable, the bake stores per tile `mip_error` = maximum absolute difference between the tile and the upsampled parent tile; the per-level maximum is a table in the index used by the LOD model and by a test that asserts it does not exceed the skirt depth budget.
- Seam test (14-02): sampling two adjacent patches' shared border yields identical heights when both use the same level, and differs by at most `mip_error` otherwise.

### 3.6 LOD error bounds

- Analytic generator bounds (`LodModel::from_terrain`) do not apply. The dataset arm supplies `LodModel::residual(level)` = max over tiles of `mip_error` at the matching level plus the detail-noise amplitude bound at that level, both read from the index at load. It stays global per level, as the interface requires.
- Stronger and cheap: the index holds per-tile `min`/`max`. A new optional `HeightProvider::cell_range` lets selection ask for a cell's `HeightRange` without any resident ancestor, replacing "ancestor range widened by residual" for dataset planets (the hook is `HeightRange` in `lod/cull.rs` and the use in `lod/select.rs`/`requests.rs`). Tight ranges keep the extruded-footprint culling of ADR-0012 effective over the Himalaya, which a global residual would not. Add detail amplitude to both ends.
- Soundness test: for sampled cells, every vertex height lies within the index range (+/- detail bound).

### 3.7 Colour path

Today the surface is `uv = (palette column from altitude + latitude, ramp row from slope + dryness)` into a procedural palette. Real Earth needs data colour. Options:

- **A. Class palette, no engine change.** Surface class picks the ramp row, a climate/altitude axis picks the column, shallow-to-deep water depth uses the water column. Fully reuses the shader and v4 layout. Cheap, looks like a good stylised Earth, not photographic.
- **B. Per-vertex RGB8 (cell payload v5, 56-byte vertex).** Real imagery from the first slice. Cost: the generic `VertexLayout` extension that ADR-0020 deferred, plus a shader variant. Vertex density limits colour detail to mesh spacing.
- **C. Per-tile colour texture streamed with the mesh.** Decouples colour detail from mesh density (a 10 m land-cover look on a 300 m mesh). Largest change: a texture streaming path through `engine-assets` and the render backend.

Recommendation: A for the very first orbit render (no engine change, fastest recognisable Earth), B in plan 14-03 if the A render is not recognisable enough from orbit, C deferred to a later "close-up colour" slice. Snow line and ice come from the surface class (ice sheets from the ice-surface height variant; snow from altitude plus latitude as in the existing `COLD_M` model) and shallow water from the bathymetry depth. Blue Marble includes baked shading only in its "with topography" variants: use the plain base so the engine lights it itself.

### 3.8 Ocean, coastline, datum, exaggeration

- **Water is a class, not a height sign.** Land below sea level exists (Dead Sea about -430 m, Death Valley, the Caspian depression and the Qattara and Turpan basins, U for the numbers). Clamping at 0 would flood them. The ocean/inland-water mask is a separate baked class layer. Geometry: sea level fixed at 0; the mesh height over water is 0, bathymetry only drives colour (depth tint), because the engine has no transparent water. Real seabed geometry is available through `height` for later (a camera that can go under the surface, or a transparent-water slice).
- **Coastline precision.** A 1.85 km grid gives blobby coasts. The zero crossing of the interpolated height is smooth, but small islands and narrow straits vanish. Natural Earth coast/land polygons rasterised into the class layer (plan 14-07) sharpen it; a per-vertex coast clamp as in v3 (rock fade `COAST_ROCK_FADE_M`) stays.
- **Datum.** ETOPO and GEBCO heights are relative to the EGM2008 geoid (V for ETOPO), which is mean sea level. The engine planet is a sphere of radius 6 371 000 m. The real Earth is an oblate spheroid (equatorial radius about 21 km larger than polar). Using the sphere keeps every exact-op rule and the cube/hex mapping untouched, and the 0.3 percent flattening is not visible from orbit; heights then mean "metres above the mean sphere". Using WGS84 would need a non-spherical base surface in the core mapping: not proposed. This is user question 3.
- **Relief exaggeration.** Reuse `relief_scale` semantics (ADR-0020 item 7): `h' = relief * h` about sea level, applied to land and ice, with a separate `bathy_scale` (default 1) for the depth tint. Range 0.1..8.0 as today. Exaggeration must apply to the detail amplitude and to the index ranges (bounds scale linearly).

### 3.9 Fine detail below native resolution

Where the camera needs finer vertex spacing than the finest baked level (`k > k_max`) the surface is the bicubic upsample of the data plus a bounded detail term.

- `h = h_data(d) + a(d) * w * n(d)` where `n` is zero-mean fractal noise built from the existing exact-op value-noise primitives (the same ones used by the hills and detail layers), seeded by `(planet seed, layer id "dataset.detail", HASH_VERSION)` and hashed on integer lattice coordinates of the finest cube lattice, not on floating directions.
- Band limitation: the lowest octave wavelength is at most the native spacing, so the noise adds only content the data cannot contain and, being zero-mean over a native cell to within the octave sum, does not shift the coarse height.
- `a(d)` is amplitude: scaled by the stored `roughness` (so plains stay smooth, mountains get crags), by the surface class (zero over ice sheet interior, water, open ocean), and damped to zero toward the coast so shorelines do not move.
- Determinism rules: only `+ - * /`, `floor`, `sqrt` (ADR-0008 item 8); lattice hash from the shared splitmix64; golden hash of a patch from a fixed fixture pyramid at 1 and N threads.
- LOD: its amplitude bound enters `residual(level)` and `cell_range`.
- Honesty: this is invented detail, tagged as such in overlay/diagnostics; the real data limit should be shown (current native spacing).

### 3.10 Streaming and caching

- Reads occur inside `CellSource::produce` on worker threads (never the render thread). The reader keeps a bounded, thread-safe LRU of decoded tiles (byte budget, for example 256 MB), memory-mapped pack files for compressed bytes, decode on demand. Cancellation: check the cell cancel token between tile decodes (a mesh needs at most a handful of tiles).
- Prefetch: the existing velocity lookahead (`planetary-app/src/lookahead.rs`) already requests cells ahead; tile decode is a side effect of those requests. No separate tile scheduler in the first slices (simplicity constraint).
- Coarse fallback: unchanged. A resident coarser cell keeps drawing until the finer cell is ready; the coarser mesh's tiles are cheap and typically still in the LRU.
- Budgets: estimated bytes per request remain mesh payload size (`cell_payload_estimate`); tile cache is reported separately in telemetry.
- Failure: a missing tile (for example a locally omitted region) returns the parent level's interpolation plus detail, never an error on the frame path; a one-time warning.

### 3.11 Determinism

- Build: bake output is data; correctness is pinned by SHA-256 of each pack file in a manifest, and the small golden fixture is regenerated and compared in CI to detect tool drift. The bake may use libm trig; cross-platform ULP differences vanish after int16 quantisation except at exact rounding ties (to be measured, risk R3).
- Runtime: reading and interpolation use only exact-op arithmetic; level selection is a pure function of mesh level. Golden hash of a v4 payload at fixed cells on the fixture pyramid, at 1 and 4 workers, identical on Windows/Linux/macOS CI.

## 4. Bake tool plan

Location: new bin crate `extensions/planetary/planetary-bake` (or an `xtask earth-bake` subcommand; the repo already has `xtask`). Preferred: separate bin crate, so heavy download and image dependencies never enter the runtime crates, and `cargo-deny` can treat it separately. All Rust (no GDAL, no netCDF C bindings): GeoTIFF only via a pure-Rust TIFF decoder, JPEG via `image`, hashing via `sha2`, HTTP via a small blocking client, compression via `lz4_flex` (pure Rust). Crate versions (U): look them up on crates.io when planning; the stack document pins versions elsewhere.

Steps
1. `bake.toml` manifest: dataset ids, URL, expected size and SHA-256, licence text, attribution string, local override path.
2. Download with resume and checksum verification into a user cache directory (`--cache`, default `target/earth-cache` or a platform cache dir). If the file exists with the right hash, skip. Offline: accept `--local <file>`. Print each dataset's licence and required attribution before use; require `--accept-licences` for non-public-domain sets.
3. Read source tiles/strips lazily (windowed TIFF reads; WorldCover tiles streamed and downsampled one by one, never loaded together).
4. For each face and each node at the finest level: direction to lat/lon (f64, trig allowed here), area-weighted source resample; derive class layer; write finest level, then build coarser levels by low-pass and decimate; compute per-tile min/max/mip_error/roughness.
5. Write pack files and index; write `ATTRIBUTION.txt` and `manifest.json` (tool version, source hashes, parameters, pack hashes).
6. `verify` subcommand: re-hash, spot check seams across face edges, report hypsometric statistics.

Data that cannot be redistributed: never copied into the repo or any release; the bake tool always fetches from the publisher and writes into the user's cache. The manifest lists `redistributable: false` for those sets and the app refuses to export them in any "data pack" command.

### Cache sizes (computed by the author, U)

Assumptions: sphere area 5.1e14 m2; cube-face oversampling factor about 1.2 over the ideal count; int16 height; pyramid overhead 4/3; lossless compression about 0.4 to 0.5 of raw for smooth land and ocean (U, to be measured on the first bake); ocean pyramid stops at 460 m native spacing; land is 29 percent of area.

| Target spacing | Samples (global, one layer) | Raw int16 | Practical (compressed, with pyramid) | Real information | Verdict |
|---|---|---|---|---|---|
| 1 km (hex L8 about 1.2 km) | about 6.1e8 | 1.2 GB | about 0.7 GB | ETOPO 60/30 s | First milestone |
| 250 m | about 9.8e9 | 20 GB (land+ocean) | about 12 GB total; ocean part is invented below 460 m so cap ocean at 460 m: about 8 GB | GEBCO 15 s at 460 m, land DEM below | Second milestone, optional |
| 90 m | about 7.6e10 | 150 GB; land only (29 percent) 44 GB | about 20 to 25 GB land + 1 GB ocean | Copernicus/NASADEM | Later, local bake only |
| 30 m | about 6.8e11 | 1.4 TB; land only 400 GB | about 150 to 200 GB | Copernicus/NASADEM | Stretch; local bake with regional windows (bake only a region the user cares about) |

A region-of-interest bake (bounding box) should be a first-class option for 90 m and 30 m so a user can bake a continent. The index supports holes (missing tiles fall back to the parent level).

## 5. Phased plan (proposed numbering 14-xx, Phase 14 is a placeholder)

Sizes: S = under a day of work, M = 1 to 3 days, L = 3 to 7 days.

| Plan | Title | Size | Delivers |
|---|---|---|---|
| 14-01 | Format and bake skeleton | M | Pyramid file format and index spec (document + reader/writer in `planetary-dataset`), manifest, checksums, `planetary-bake` download/verify only, tiny synthetic fixture pyramid, unit tests |
| 14-02 | Height provider and `PlanetTerrain` dataset arm | L | `HeightProvider` trait, enum arm, cube and hex sampling by direction, `--planet earth:<dir>`, residual and range from index, determinism and seam tests on the fixture |
| 14-03 | First slice: Earth from orbit | M | Bake ETOPO 60 s plus Blue Marble 2 km to about 1 km pyramid; ocean mask; sea level 0; colour option A (class palette) and, if needed, B (v5 vertex colour); offscreen PNG renders of orbit views inspected before asking the user to fly |
| 14-04 | Streaming integration and tile cache | M | LRU and mmap tile cache with budgets, telemetry, missing-tile fallback, descent benchmark gate on the dataset arm (same 8 ms gate) |
| 14-05 | Higher resolution and detail | L | GEBCO 15 s, NASADEM or Copernicus land (local), mip building, roughness layer, detail noise with determinism goldens, region-of-interest bake |
| 14-06 | Land cover, ice and snow line | M | WorldCover and MCD12Q1 class layer, snow/ice, shallow water tint, relief and bathy scale settings |
| 14-07 | Coast refinement and hydrology | M | Natural Earth coast/lakes rasterised into class layer, Dead Sea style below-sea-level land; rivers (HydroRIVERS) as a mask or width layer only after licence check |
| 14-08 | Validation, licences, docs | S | Hypsometric test, golden fixtures, `THIRD_PARTY_DATA.md`, ADR-0021 acceptance, human flight |

Recommended first slice (plans 14-01 to 14-03): ETOPO 2022 60 s (about 1.85 km) plus Blue Marble 2 km gives a recognisable Earth from orbit with two downloads, no land DEM licence questions, and a sub-gigabyte cache. Then 30 s, then GEBCO 15 s.

### Tests

- **Determinism:** golden hash of v4 payloads from the fixture pyramid at fixed cells (cube and hex), 1 and 4 workers, all CI platforms. Detail noise golden hash.
- **Seam continuity:** border samples between adjacent patches at the same level equal bit for bit; across face edges equal; across levels differ by at most the index `mip_error`; skirt depth covers it.
- **Index soundness:** every sampled vertex height within `cell_range` (+ detail bound); `residual(level)` bound test like the 2000-pair test of ADR-0020 item 4.
- **Golden fixtures, licence-safe:** tiny windows (for example 129 x 129 nodes) cut from GEBCO or ETOPO (public domain) around two or three recognisable features, plus a synthetic analytic fixture (a spherical-harmonic-like function) for exactness tests. Each fixture ships with its attribution. No Copernicus-derived fixture in the repo.
- **Statistics versus the real hypsometric curve:** from the baked 1 km pyramid compute the area-weighted hypsometric curve and compare to the source grid (tolerance in percentile heights). Sanity ranges from the literature (U, from memory, to be cited when implemented): land about 29 percent of area, mean land elevation about 840 m, mean ocean depth about 3.7 km, extremes about +8.8 km and about -10.9 km.
- **Visual:** offscreen renders at set viewpoints (full disk orbit, Himalaya, Mediterranean, Caribbean, Antarctica, Amazon delta) compared against reference photographs by eye by the author first (project memory: render and look before asking the user to fly).

### Risks

- R1 Licence ambiguity: ETOPO embeds sources with non-commercial upstream terms (FABDEM). Mitigation: GEBCO as an alternate base; decision by the user (Q5).
- R2 Download availability: NOAA/CEDA URLs and cloud migration. Mitigation: checksum pinning, `--local`, mirror notes.
- R3 Bake cross-platform drift: ULP differences in trig before quantisation. Mitigation: data checksum on the fixture only, runtime never recomputes.
- R4 Colour realism with per-vertex colour: coarse look. Mitigation: option C later.
- R5 Disk and time at 90 m and 30 m: regional bakes only.
- R6 Surface models (canopy) look wrong at fine scales: document; prefer bare-earth sources when licences allow.
- R7 LOD cost: tight ranges depend on index quality; benchmark gate must hold on the dataset arm.
- R8 Sphere versus ellipsoid fidelity: accepted limitation, documented in `docs/limitations.md`.
- R9 Scope creep into geospatial ingestion: this reverses the P0 scope line for a later milestone only (todo note of 2026-11-28); contained in the extension and tool crate, no core change.

## 6. Questions and decisions needed from the user

1. **Resolution target and first milestone.** Is a recognisable 1 to 2 km Earth (ETOPO 60/30 s plus Blue Marble) the right first deliverable, with 460 m global (GEBCO 15 s) as the second and 90 m or 30 m land as optional stretch?
2. **Disk budget.** What is the maximum on-disk cache you accept for the default bake (about 1 GB, about 10 GB, about 30 GB, or regional bakes of 100+ GB)? And is a "region of interest" bake acceptable for 90/30 m?
3. **Datum: sphere or ellipsoid.** Keep the current sphere (mean radius 6 371 000 m, height above mean sea level) or add a WGS84 ellipsoid (about 21 km flatter at the poles, requires a non-spherical base in the core mapping)? Recommendation: sphere.
4. **Licence stance on non-commercial and share-alike data.** Confirm: exclude FABDEM (CC BY-NC-SA), OSM (ODbL) and GSHHG from anything shipped; allow them only as local-bake options with user acceptance? Or exclude entirely?
5. **ETOPO versus GEBCO as the base.** ETOPO 2022 states free commercial use but merges upstream data including some with other terms; GEBCO is clearly public domain. Prefer ETOPO (simpler, has geoid and ice/bed variants) or GEBCO (cleaner provenance, same resolution as ETOPO 15 s)?
6. **Distribute baked data?** Only a build-locally tool (recommended), or also published data packs for the public-domain sets? Copernicus-derived packs would be a separate pack with notices (Article 6).
7. **Ice and bedrock.** Show Antarctica and Greenland ice-surface heights (recommended) or bedrock? Option for both via a flag?
8. **Which Blue Marble month, and snow.** One fixed month (for example one with least snow cover, or June), a per-season selector, or an annual composite? And should the snow line follow the engine's climate model rather than the photograph?
9. **Colour approach.** Accept option A (class palette) for the first orbit render, with per-vertex colour (B) if not recognisable, and texture colour (C) later? Or go directly to B or C?
10. **Ocean geometry.** Keep flat water at sea level with depth-tinted colour (recommended), or plan transparent water with real seabed geometry?
11. **Detail noise policy.** Allow invented fine detail below the native resolution (clearly labelled) or show the pure bicubic data (smooth, honest)? Default detail amplitude cap?
12. **Rivers and borders.** Is drainage (rivers) required before the first public milestone, and is a political borders overlay in scope (separate from physical terrain, for the strategy reference app)?
13. **Time reference.** Real Earth shifts with time (ice, seasons, sea level). Fixed epoch is assumed; confirm.
14. **Phase numbering and ordering relative to the existing roadmap** (Phase 11 gap fixes, Phase 12 normals, tile-cache prerequisite in the multi-scale todo): where does milestone C slot in?

## Addendum 2026-11-28 (plan 14-03): Blue Marble verified, colour source chosen

Read on 2026-11-28 (V = the page or file was read or the value measured):

- (V) Visible Earth and `earthobservatory.nasa.gov` now redirect to `science.nasa.gov/earth/earth-observatory/`. The Blue Marble Next Generation page is https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation and its "Base Map" download page https://science.nasa.gov/earth/earth-observatory/blue-marble-next-generation/base-map/ lists, per month, a 21600 x 10800 (2 km) JPEG and GeoTIFF plus 5400 x 2700 and eight 21600 x 21600 (500 m) tiles. The plain base map has no relief or bathymetry shading (the "topography and bathymetry" variants do; they are not used).
- (V) File used: `https://assets.science.nasa.gov/content/dam/science/esd/eo/images/bmng/bmng-base/september/world.200409.3x21600x10800_geo.tif`, 182 069 876 bytes (Content-Length), 8-bit RGB, chunky, deflate strips of one row, pixel-is-area, tie point (-180, 90), 1/60 degree, SHA-256 `7865f4ff14bbe8a3e709cc2219fb44f34f76953a3bae47e884a3ce7f94cc18fa` (one verified download; NASA publishes no hash). The `dynamicimage/` variant of the same path serves 100 kB thumbnails: do not use it.
- (V) Download speed measured with a 20 MB range request: `assets.science.nasa.gov` about 40 MB/s (the whole GeoTIFF came at 63 MB/s). No other host was needed.
- (V) Terms: the page states only "Anyone using or republishing Blue Marble: Next Generation please credit NASA Earth Observatory"; data courtesy Reto Stockli, NASA/GSFC (credit text on the SVS page: "NASA's Goddard Space Flight Center"). No licence text is given. NASA's media page (https://www.nasa.gov/nasa-brand-center/images-and-media/) says NASA material is "generally not subject to copyright in the United States", that NASA should be acknowledged as the source, and that the NASA insignia, logotype and identifiers are not in the public domain. Treated as: derived colour tiles may be shipped with the credit; no NASA marks.
- (V) Content measured at full resolution: the deep ocean is the uniform fill colour (2, 5, 20) in both September and March (the page says deep oceans are not in the source data), and there is no sea ice in any month sampled (Arctic, Hudson Bay, Weddell and Ross seas are fill or ordinary water colour). Sea ice is therefore not available from this source. Black Sea and Caspian: the Black Sea is the deep fill, the Caspian is dark (0, 5, 3); large lakes are almost black. The top 60 rows (above 89 degrees north) and the last columns carry mosaic artefacts (a grey streak along the +180 meridian north of 80 degrees).
- Month: September. Vegetation is at its end-of-summer state (green Congo, Amazon, boreal forest, brown Sahel and Australia that match photographs), Northern Hemisphere seasonal snow is at its minimum (Siberia and Canada are snow-free except the high Arctic and the mountains), while the ice sheets and Himalayan snow stay white. June has more northern snow on Siberia and Hudson Bay; March has snow over most of Canada and Russia.
- Resolution: 2 km for the first slice (1.85 km per pixel, level 4 of the pyramid is 2.45 km). The 500 m tiles (eight GeoTIFF files, 2.5 GB, pinned in the bake catalogue as `bmng500-base-2004-09-a1` to `-d2`) were downloaded in plan 14-05 and baked by the streaming colour builder; the original note follows: they were the upgrade for a later slice (the colour pyramid would then reach level 6 and the builder needs streaming instead of the in-memory build).
