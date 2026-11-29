---
phase: 14-real-earth-dataset-planet
plan: 01
subsystem: planetary-dataset, planetary-bake
tags: [dataset, pyramid, lz4, bake, geotiff, real-earth]
requires: []
provides: [planetary-dataset (Tile, codec, Index, build_pyramid, Dataset, HeightProvider), planetary-bake (bake, verify, inspect, hash, fetch, list)]
requirements: [DATA-* (not yet defined)]
---

# Phase 14 Plan 01: format and bake skeleton Summary

The pyramid format, its deterministic builder and reader, and the offline bake tool exist and are tested on synthetic data. No real dataset was downloaded or read; `PlanetTerrain` is untouched.

## What was built
- `extensions/planetary/planetary-dataset` (tier 7, trig-free, deps: engine-sdk, planetary-core, lz4_flex, thiserror)
  - Tile: `(T+1)^2` int16 nodes, T a power of two 4..=256 (header field, default 256); tile `(face, t, x, y)` node `(i, j)` is `vertex_dir(id, T, i, j)`, sample level `t + log2 T`.
  - Codec: horizontal delta, byte planes, `lz4_flex` block; constant tiles store nothing.
  - Index: 72-byte header (magic, version, T, finest level, datum, radius, pack length, manifest hash) and 27-byte entries (id, offset, length, min, max, flags, mip_error), sorted, binary search, per-level max mip error.
  - Builder: finest level from a `TileSource`, coarser levels by a [1 2 1] low-pass (edge nodes filtered along the edge, corners copied, so shared nodes stay bit-identical), mip_error against the bilinear upsample of the parent, parallel subtrees with ordered commit (bytes independent of worker count).
  - Reader: `Dataset` (file or memory, 16-tile decoded cache, no mmap because `unsafe` is forbidden), `HeightProvider { max_sample_level, height_at_dir, tile_height_range, mip_residual }`, exact `node_height`, fallback to coarser levels for missing tiles.
- `extensions/planetary/planetary-bake` (tier 8; deps: tiff, sha2): GeoTIFF (strips and tiles, georeference from tags or `--extent`) and raw i16/f32 sources, windowed row reads, mosaic of aligned tiles, reprojection (tangent-plane supersampling, bilinear between cell centres, pole mirroring), `bake`, `verify`, `inspect`, `hash`, `list`, and `fetch` (curl, SHA-256, dry run unless `--download`).
- Policy: workspace members and pinned deps, layer rows, `deny.toml` wrappers for `tiff` and `lz4_flex`, `.gitattributes` binary rules, dependency-direction doc, ADR-0021 implementation notes.

## Gates
- `cargo fmt --check` clean; `cargo clippy -D warnings --all-targets` clean for planetary-dataset, planetary-bake and planetary-core.
- `cargo test`: planetary-dataset 11 tests, planetary-bake 9 tests, `cargo test -p xtask --locked` all pass; `cargo xtask check-deps` and `check-canary` OK; `cargo build --workspace --locked` OK.
- `cargo deny check`: advisories, bans, licenses, sources ok (new crates: lz4_flex MIT, tiff MIT, sha2 MIT or Apache-2.0; transitive deps pass the existing allow list; only duplicate-version warnings, which the repo config keeps at warn).

## Tests that matter
Codec round trip incl. int16 extremes and corrupt payload; shared edge nodes equal at every level across tiles and faces (keyed by direction bits); index min/max equal the data and bound all samples, mip_error matches an independent computation; identical bytes at 1, 3 and 4 workers (dataset and full bake); sample accuracy against an analytic field (under 1 m at the finest level, exact at nodes); missing-tile fallback; no banned math identifiers in dataset sources; committed 3 KB synthetic fixture reproduces byte for byte; reprojection of an analytic lat/lon GeoTIFF (360x180 and 180x90 sources, down- and upsampling, whole globe including poles and antimeridian) within 2 and 3 m of the field at every node; verify detects a flipped pack byte; downloads need `--download` (a dry run creates nothing).

## Measured (synthetic smooth data, release build, 16 workers; not real data)
Reprojecting a 21600 x 10800 raw grid: finest level 4 (2.4 km) 12 s, level 5 (1.2 km) 19 s, pack 270 MB (synthetic data compresses to about 25 percent; real terrain will be larger). `verify` of level 4 under 1 s.

## Not done / limitations
- No real data was fetched or parsed. GeoTIFF reading is covered by files produced by the `tiff` encoder only (strip layout, uncompressed): real-file features (PixelIsPoint georeferencing, tiled layout, deflate compression, nodata tag, a single huge strip) are untested against a real GEBCO tile. `inspect` prints the layout so it can be checked before a long bake.
- NetCDF is not read (NetCDF-4 is HDF5; no pure-Rust reader). Use the GeoTIFF distribution.
- No pinned GEBCO SHA-256 (none was available; none invented). `fetch` prints the hash and requires `--sha256` to count as verified.
- Regional (hole) bakes are not implemented: the builder asks the source for every finest tile; incomplete sources need `--fill-missing`.
- Downloads use the system `curl` (no pure-Rust TLS stack fits the licence and pure-Rust rules without an exception); the GEBCO zip must be unzipped by the user (`tar -xf` works on Windows 10 and later).
- `HeightProvider` lives in `planetary-dataset`, not `planetary-core` as ADR-0021 drafted; moving it is a 14-02 decision. Direction to cell lookup uses bisection (about 2 microseconds per sample at deep levels, not measured); a faster lookup is a 14-02/14-04 optimisation. Runtime interpolation is bilinear in the tangent coordinate (no bicubic yet); mip_error is measured in lattice-index space, and the runtime fraction warp is far below one metre of height for the cell sizes involved.
- No colour layer, class layer or roughness layer yet (14-03, 14-05, 14-06).

## First real bake (user instructions)
1. Show what would be fetched (nothing is downloaded): `cargo run --release -p planetary-bake -- fetch --dataset gebco2026-ice --cache target/earth-cache`
2. Download (publisher figure 4.0 GB zip, GeoTIFF ice-surface variant, public domain, credit required): add `--download`. The tool prints the SHA-256; compare it with the value on the GEBCO download page if one is listed, and pass it as `--sha256 <hex>` on later runs. No checksum is pinned in the repository because none could be verified.
3. Unzip into a new directory, for example `tar -xf target/earth-cache/gebco_2026_geotiff.zip -C target/earth-cache/gebco` (expected from the 2024 layout, unverified: 8 GeoTIFF tiles of 21600 x 21600 int16, 90 x 90 degrees each).
4. Check one tile: `cargo run --release -p planetary-bake -- inspect target/earth-cache/gebco/<first>.tif`. Expect 21600 x 21600 int16, a geographic extent, 15 arc-second cells. If the chunk size shown is huge (one strip for the whole image), tell me before baking: reading would be slow.
5. Bake about 1.2 km (finest level 5, tile 256): `cargo run --release -p planetary-bake -- bake --out target/earth/gebco-l5 --finest-level 5 --dataset gebco2026-ice --workers 16 --source <tile1>.tif --source <tile2>.tif ...` (all 8 tiles) `--attribution "GEBCO Compilation Group (2026) GEBCO 2026 Grid"`
6. Verify: `cargo run --release -p planetary-bake -- verify target/earth/gebco-l5`

Expected output size (estimates from tile counts; compressed sizes are guesses until a real bake): finest level 5 = 8190 tiles, spacing 1.22 km, raw 1.08 GB, compressed about 0.4 to 0.7 GB; level 6 = 32766 tiles, 0.61 km, raw 4.3 GB, compressed about 1.5 to 2.5 GB (the roughly 460 m GEBCO native step sits between levels 6 and 7); level 7 = 131070 tiles, 0.31 km, raw 17.3 GB, over the 10 GB budget. Expected time: minutes (the synthetic level 5 took 19 s; real sources add decode time).

A small real clip (a few MB, cut by the user from GEBCO's grid download tool, any 1 degree window) is what I would need to test real GeoTIFF georeferencing before the full bake.

## Next
14-02: integrate `HeightProvider` into `PlanetTerrain` (dataset arm), `--planet earth:<dir>`, residual and cell range from the index, seam and determinism tests on the fixture.
