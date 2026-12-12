# ADR-0066: CC0 texture import tool, source sidecar and the real starter set

- Status: accepted (unstable)
- Date: 2026-12-12
- Requirement/Phase: TEX-01..05 / v1.10 Phase 52
- Related: ADR-0060 (material files), ADR-0062 (GPU pass limits)

## Context

The lab only had 256 px procedural maps. A photographic sheet needs scanned PBR sets. ambientCG publishes CC0 packs as zips of per-map images (`<Id>_<res>-<fmt>_<Map>.<ext>`). Licence: Creative Commons CC0 1.0 Universal, confirmed from <https://docs.ambientcg.com/license/> and the asset pages on 2026-12-12 ("free to use without attribution - even in commercial circumstances"); attribution is recorded anyway.

## Decision

1. **Tool.** `conventional_3d::material_import::import_pack` plus the example `import_material`; no new dependency (it takes an unpacked folder, unzipping stays a shell step). Slot mapping: Color/Albedo/BaseColor/Diffuse -> `albedo` (sRGB, the only sRGB slot, ADR-0060); NormalGL/Normal -> `normal` (OpenGL, +Y up, what the lab expects); NormalDX only when no GL map exists, green flipped, with a note; Roughness, Metalness/Metallic, AmbientOcclusion/AO, Displacement/Height -> linear `roughness`, `metallic`, `ao`, `height`. Other files (preview PNG, `.blend`, `.usdc`, `.mtlx`) are ignored; two files for one slot are an error.
2. **Bit depth.** `decode_image` accepts 8-bit only, so the importer narrows 16-bit input; scalar maps keep the red channel and are written as 8-bit grey PNG (Lanczos3 when downscaled), colour and normals as RGB PNG (best compression, adaptive filter).
3. **Missing maps** are factors in the `.material.ron`: no Color -> `base_color` 0.5 grey, no Roughness -> `roughness` 0.8; maps that exist get factor 1.0 (metallic 1.0 with a Metalness map, else 0). Notes are printed.
4. **Size policy.** Header pass first: per-map dimension cap (default 2048, hard 8192), total decoded bytes at 4 per texel (default 128 MiB, the loader's own view), optional `--size` downscale of the longer side; typed `PackError` (`MapTooLarge`, `TotalTooLarge`, `Decode`, `NoMaps`, `Duplicate`, `BadOption`); nothing is written when a header check fails. The loader gains a total cap of 256 MiB per material (`MaterialError::MaterialTooLarge`) next to the per-map caps (4096 px, 16 MiB file).
5. **Sidecar.** `<name>/source.ron` = `(source_url, licence, credit, pack)`, parsed into `MaterialData::source`. A test requires it for every folder under `assets/materials` (the six procedural folders carry `MIT OR Apache-2.0`, written by `gen_materials`), requires the folder to be listed in `assets/materials/README.md`, and requires CC0 ones to be ambientCG URLs.
6. **Starter set.** Nine ambientCG packs (Rock030, Bricks059, PavingStones070, Clay002, Gravel023, Rock035, Plaster003, Wood066, Ground037), fetched as `1K-JPG` zips with curl from `https://ambientcg.com/get?file=<Id>_1K-JPG.zip` (302 to the CDN), imported at **512 px** into `assets/materials/<id lower case>`; about 13.5 MB. Names differ from the procedural set, whose goldens are unchanged. Normal strength and parallax were tuned by hand in the `.material.ron` files.

## Alternatives Considered

- 1K as checked in: the GPU texel binding holds one u32 per texel in one 128 MiB binding, so nine materials with five 1K maps (about 189 MB) do not fit, the repository budget (about 25 MB) is exceeded roughly fourfold (about 50 MB of PNG), and with no mip maps (Phase 55) a 1K map on a 500 px sphere only adds aliasing. 1K and 2K import fine (`--size` omitted) and render on the CPU.
- A zip reader in the tool: a new dependency for something `tar -xf` does.
- JPEG storage in the loader: smaller files, but a second decode path and lossy normals; PNG at 512 fits the budget.

## Consequences

- Downscaling filters sRGB bytes and normals directly: slightly darker averages and unnormalised vectors (the shader renormalises).
- 2K sets need either fewer maps per sheet or a split texel binding / packed scalar maps in `GpuSheet`; the typed packing error says so.
- ambientCG may change or remove a pack id; the checked-in files are the copy of record.

## Evidence

`material_import` unit tests (synthetic pack with a 16-bit map, missing maps, NormalDX fallback, caps, downscale), `tests/material_sources.rs`, `docs/images/material-sheet-reference.png`.
