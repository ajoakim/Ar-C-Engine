# ADR-0021: Dataset-Backed Planets (Real-Earth Height and Colour Source)

- Status: proposed
- Date: 2026-11-28
- Requirement/Phase: DATA-* (to be defined) / Phase 14 (provisional numbering)

## Context

Planets are generated from a seed (generator v1 to v3, ADR-0008, ADR-0020). The project now wants a planet that is as close to the real Earth as practical: real elevation and bathymetry, coastlines, land-cover colour, ice and later drainage. It must stream through the same LOD and streaming path as generated terrain; procedural generation stays for fictional planets. This reverses the P0 scope line "no geospatial ingestion" for a later milestone only (HLD 22.4). The engine core must stay free of planetary specifics, so everything lands in the planetary extension and an offline tool. Research, dataset survey, licence reading and cache-size estimates are in `.planning/research/real-earth-data.md` (items marked unverified there remain unverified here).

Forces from the existing code: the deterministic path bans trigonometry (ADR-0008 item 8), so a latitude/longitude grid cannot be indexed at runtime; `PlanetTerrain` is a concrete struct threaded through `Topology::build_mesh`, `LodModel::from_terrain` and the border-normal code; heights are floored at `sea_level`; the cell payload vertex layout is fixed at 52 bytes with a palette `uv` attribute; LOD ranges come from measured payload heights widened by `LodModel::residual` (ADR-0012).

## Decision

1. **Cube-face pyramid, reprojected offline.** The runtime format is a quadtree tile pyramid on the six cube faces, addressed by the existing `PatchId` (face, level, x, y) at tile level `t`, sample level `k = t + 8`. Tiles are 257 x 257 vertex-registered nodes (256 intervals) so edge nodes are shared with neighbours and across face edges (matching the shared-border convention of ADR-0010). Direction to (face, u, v) is division only, so runtime sampling stays exact-op. Both topologies use the same pyramid: the cube topology maps a patch to its tile region, the hex topology samples by direction with interpolation. Equirectangular runtime indexing is rejected (needs `asin`/`atan2`); a hex-aligned pyramid is rejected (two-parent edge children, pentagons, ADR-0011). The bake tool does lat/lon to cube reprojection and may use libm trig because its output is quantised data pinned by checksum.
2. **Height source abstraction inside `PlanetTerrain`.** `PlanetTerrain` stays a concrete type; internally it holds an enum `Source { Procedural(..), Dataset(Arc<dyn HeightProvider>, ..) }`. `HeightProvider: Send + Sync` is a small trait defined in `planetary-core` with `sample(d: DVec3, spacing: f64) -> DatasetSample` and an optional `cell_range`. The implementation lives in a new crate `extensions/planetary/planetary-dataset` (format, reader, tile cache). No `engine-*` crate changes, no new trait at every call site. Config gains `TerrainSourceConfig { Procedural(TerrainParams), Dataset { cache_dir, detail, relief } }`; the app gets a `--planet earth:<dir>` option. CPU stays the truth for collision: the collider uses the same provider and spacing rule.
3. **Sample format.** Heights are int16 metres (1 m step) with a horizontal-delta predictor and a pure-Rust LZ4-class compressor (decision about zstd left open, see Consequences). Separate layers, each able to stop at its own level: surface class (u8), colour (RGB8), roughness (u8). Normals are derived from height at runtime, never stored. One index file (header with magic, version, manifest hash, radius, datum flag; per level a sorted table of PatchId raw id, offset, length, min, max, flags, mip-error), tiles in a few pack files; memory-mapped, binary-searched by id.
4. **Resampling.** The bake low-passes each level before decimating (area-weighted at the finest level, separable 1 3 3 1 filter between levels). The runtime pyramid level is a pure function of the mesh level, never of residency, so output is reproducible and independent of the cache. Interpolation is bilinear (bicubic when oversampling) using `+ - * /` only. Level mismatch at a border between L and L+1 is bounded by a baked per-tile `mip_error` and absorbed by skirts (ADR-0010) and geomorphs (ADR-0014), with a test.
5. **LOD bounds.** The dataset arm replaces the analytic residual with the per-level maximum of `mip_error` plus the detail-noise amplitude bound, read from the index; and may provide an exact per-cell `HeightRange` from the stored min/max so selection needs no resident ancestor. Both stay sound by test.
6. **Fine detail below native resolution.** Beyond the finest baked level the surface is the bicubic upsample plus an amplitude-bounded zero-mean fractal term built from the existing exact-op value-noise primitives, hashed on integer cube-lattice coordinates with a dedicated layer id and `HASH_VERSION`; lowest octave wavelength at most the native spacing; amplitude scaled by the stored roughness and surface class, zero over open water and ice interior and damped at coasts. Its bound enters the residual. It is labelled as invented detail in diagnostics.
7. **Water, datum and relief.** Water is a surface class layer, not the sign of the height (land below sea level exists). Sea level is 0; mesh height over water is 0, bathymetry drives a depth tint. The planet remains a sphere of radius 6 371 000 m with heights above mean sea level (geoid-referenced source data approximated as sphere-relative); an ellipsoid is not adopted. `relief_scale` semantics (ADR-0020 item 7) apply about sea level to land and ice; bathymetry has its own scale for tint.
8. **Colour.** The first orbit render uses a class palette over the existing v4 layout and shader (no engine change). If it is not recognisable, a v5 payload with per-vertex RGB8 follows (needs the generic `VertexLayout` extension ADR-0020 deferred). Per-tile colour textures are deferred.
9. **Streaming.** Tile reads and decode happen inside `CellSource::produce` on worker threads through a bounded thread-safe LRU of decoded tiles over memory-mapped pack files; the render thread never touches the disk. Existing velocity lookahead drives prefetch; coarse fallback is unchanged. A missing tile falls back to the parent level plus detail with a one-time warning, never an error on the frame path.
10. **Bake tool and licences.** A separate bin crate `extensions/planetary/planetary-bake` downloads from the original publishers with SHA-256 verification into the user's cache, reprojects, builds the pyramid, writes the index, `manifest.json` and `ATTRIBUTION.txt`. Pure-Rust dependencies only (no GDAL, no netCDF C bindings). Global or regional tile packs are never committed to the repository; only tiny public-domain golden fixtures are. Class rules: public-domain or attribution-only data (GEBCO, ETOPO 2022, Natural Earth, NASA land-cover and imagery, CC BY 4.0 WorldCover) may be baked into optional data packs with a `THIRD_PARTY_DATA.md` entry; Copernicus GLO-30 may be redistributed only as a separate pack carrying the notice and the downstream obligations of its licence (Articles 6(a) to 6(e)); FABDEM (CC BY-NC-SA), OpenStreetMap-derived data (ODbL), GSHHG (LGPL) and licence-ambiguous sets are local-bake only or excluded. Default distribution is "the user runs the bake tool". The code stays `MIT OR Apache-2.0`; data licences are separate and recorded.
11. **Determinism.** Runtime reading and interpolation use only exact-op arithmetic; goldens hash v4 payloads from a fixture pyramid at 1 and 4 workers on all CI platforms; the bake is checked by manifest hashes on the fixture.
12. **First slice.** ETOPO 2022 60 arc-second ice-surface heights (about 1.85 km) plus NASA Blue Marble Next Generation 2 km plain base colour, baked to a roughly 1 km, sub-gigabyte pyramid; then 30 arc-second, then GEBCO 15 arc-second (about 460 m), then land at 90 m and 30 m as local bakes. Proposed plans 14-01 to 14-08 are listed in the research document.

### Accepted decisions (user, 2026-11-28)

These answer the open questions of the research document (section 6). The ADR status stays `proposed` until the first slice is rendered, inspected and flown.

1. **Resolution plan.** 1 to 2 km Earth first, then about 460 m global, then 90 m and 30 m land only as optional regional bakes. Disk budget about 10 GB.
2. **Datum.** Keep the sphere (radius 6 371 000 m, heights above mean sea level). No ellipsoid.
3. **Base data.** Heights from GEBCO (public domain), 15 arc-second grid downsampled for the first slice (this supersedes the ETOPO 60 arc-second first slice named in item 12 above; the ETOPO upstream-licence question is moot). Colour from a NASA Blue Marble style plain base image for the first slice.
4. **Licence stance.** Non-commercial and share-alike data (FABDEM, OpenStreetMap-derived data, GSHHG and similar) is excluded from every shipped asset; it may exist only as a local-bake option that is off by default.
5. **Distribution.** Build locally by default. No baked packs are committed to git; only tiny public-domain fixtures are.
6. **Water.** Flat water at sea level with a depth tint; no seabed geometry.
7. **Detail.** Invented fine detail below the native resolution is allowed, with a capped amplitude and a diagnostics label.
8. **Ice.** Antarctica and Greenland show the ice surface.
9. **Scope.** Rivers and political borders are not needed for the first public milestone.
10. **Colour path.** Class palette first, then per-vertex RGB if the class palette is not recognisable.
11. **Compression.** Pure-Rust LZ4 only (`lz4_flex`); no C dependency, so the zstd question is closed.
12. **Ordering.** This work is Phase 14, user-prioritised next, ahead of further procedural terrain tuning.

### Implementation notes from plan 14-01

- The reader trait `HeightProvider` is first defined in `planetary-dataset` (not in `planetary-core` as drafted above) so that the format crate has no consumer-side dependency cycle; whether it moves to `planetary-core` for the `PlanetTerrain` dataset arm is a plan 14-02 decision.
- The workspace sets `unsafe_code = "forbid"`, so the pack files are read with ordinary positioned reads behind a small decoded-tile cache, not memory-mapped (this deviates from item 3 above; revisit only with a measured need in plan 14-04).
- Tile size is a header field (a power of two from 4 to 256, 256 by default) so tiny fixtures stay small; the sample level of a tile at level `t` is `t + log2(tile size)`.
- Within a lattice cell the runtime interpolates linearly in the cube-face tangent coordinate (exact-op, no inverse tangent); at lattice nodes the stored value is returned bit for bit.
- Coarse levels are built by a separable [1 2 1] low-pass of the finer level on the vertex-registered lattice, with tile-edge and tile-corner nodes filtered along the edge only (corners copied), so nodes shared by neighbouring tiles and faces stay bit-identical at every level.
- Earth axes for the bake: polar axis +Y (the engine climate axis), longitude 0 at +X, east towards -Z, right-handed. Trigonometry is used only in `planetary-bake`.
- Reprojection averages over the node footprint by supersampling the source in the tangent plane at the node direction (footprint a pure function of direction and level), not over a latitude/longitude box, so shared nodes agree across faces and the polar caps need no special case; a global source continues across the poles on the opposite meridian.
- Not done in 14-01: regional (hole) bakes (the builder requires every finest tile; sources must cover the globe or `--fill-missing` is used), NetCDF input, a pinned GEBCO checksum, tiled-TIFF and compressed-TIFF reads against real files (only the strip layout is covered by synthetic tests).
- The bake tool uses the system `curl` for `--download` (no pure-Rust TLS stack passes the licence and pure-Rust constraints without a scoped exception) and `sha2` for checksums. GeoTIFF and raw rasters are read; NetCDF-4 (HDF5) is not (no pure-Rust reader), so the GeoTIFF GEBCO distribution is used.

## Alternatives Considered

- Equirectangular pyramid indexed at runtime: needs trig on the deterministic path (ADR-0008) and wastes polar samples.
- Hex-cell-aligned pyramid: edge children have two parents and pentagons break rectangular tiles (ADR-0011); would not serve the cube topology.
- A new trait at every `PlanetTerrain` call site: wide blast radius, against the simplicity constraint; the enum inside the struct keeps signatures.
- Float32 heights: double the size for no visible gain at 1 m step; may be reconsidered for sub-metre sources.
- Storing normals: heights suffice (ADR-0020); doubles size.
- Per-vertex colour only: coarse; kept as the second step, textures later.
- Including OSM or FABDEM in the shipped set: share-alike and non-commercial terms conflict with an open MIT/Apache repository.
- Committing baked tiles to git: size, and licence flow-down for some sources.
- Rendering real seabed geometry now: the engine has no transparent water; deferred.
- WGS84 ellipsoid now: needs a non-spherical base in the core mapping; deferred.

## Consequences

- Positive: one pyramid for both topologies; the LOD and streaming code is shared; the engine core is unchanged; licence handling is explicit; the first recognisable Earth needs two downloads.
- Negative or limited: a new crate and a tool crate; a Copernicus-derived data pack carries flow-down obligations; the sphere hides the 21 km flattening; ocean detail below about 460 m is interpolated, not measured; land elevation sources are surface models (canopy, buildings) at fine scale; detail noise is invented content.
- A level mismatch between neighbouring mesh levels creates small border differences bounded by `mip_error`; skirts and geomorph must cover it (to be proven by test in plan 14-02).
- Open items still needing a user decision: which Blue Marble month, whether the snow line follows the photograph or the engine climate model, and the fixed epoch (assumed). The other research questions are answered in Accepted decisions above.
- This ADR stays `proposed` until the first slice is rendered and inspected.

## Evidence

- `.planning/research/real-earth-data.md`: dataset licence readings (Copernicus DEM licence and ETOPO 2022 user guide read in full; others from published pages or search snippets, marked unverified where applicable), size calculations (computed, unverified), design analysis.
- Code read: `planetary-core/src/terrain.rs` (`PlanetTerrain`, `sample`, `compose*`), `planetary-core/src/mesh.rs`, `planetary-core/src/lod/model.rs`, `planetary-terrain/src/source.rs` and `uploader.rs`, ADR-0008, 0010, 0011, 0012, 0014, 0020.
- No prototype or benchmark yet; plan 14-02 and 14-04 must supply the cost and seam evidence before acceptance.
