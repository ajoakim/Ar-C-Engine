# 52-01 Summary

`conventional_3d::material_import::import_pack` and the example `import_material` convert an unpacked ambientCG-style pack into `<name>.material.ron`, PNG maps and a `source.ron` licence sidecar (ADR-0066): sRGB only for albedo, red channel for scalar maps, 16-bit narrowed to 8, NormalDX as a flipped fallback, missing maps as factors, header-checked dimension (default 2048) and total (128 MiB) caps with typed `PackError`, optional Lanczos `--size`. The loader exposes the sidecar (`MaterialData::source`) and caps one material at 256 MiB. Nine real ambientCG CC0 materials (Rock030, Bricks059, PavingStones070, Clay002, Gravel023, Rock035, Plaster003, Wood066, Ground037) were fetched with curl (`https://ambientcg.com/get?file=<Id>_1K-JPG.zip`, HTTP 302 to the CDN, no blocking), imported at 512 px (about 13.5 MB), tuned (normal strength 1.2-1.3, parallax 0.05 on the rocky ones) and rendered on the CPU sheet; the images were inspected and look like photographed materials.

Deviation: 512 px instead of 1K. Nine 1K materials need about 189 MB in the GPU pass's single 128 MiB texel binding and about 50 MB of PNG in the repository; 2K and 1K inputs import and load fine on the CPU (`two_k_inputs_import_and_load_under_the_default_caps`).

Tests: 7 `material_import` unit tests (synthetic pack with a 16-bit map, missing maps, NormalDX, over-cap, downscale, bad input, 2K), 2 in `tests/material_sources.rs` (sidecar for every folder, README listing, nine CC0 under 25 MB). Procedural starter folders got `MIT OR Apache-2.0` sidecars from `gen_materials` (their PNG bytes are unchanged).

Not done: JPEG storage, a zip reader, packing scalar maps to relieve the GPU binding (Phase 54/55 material).
