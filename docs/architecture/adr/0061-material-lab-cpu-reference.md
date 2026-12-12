# ADR-0061: Material lab sheet and CPU reference render

- Status: accepted (format unstable)
- Date: 2026-12-12
- Requirement/Phase: LAB-01 to LAB-05 / v1.9 Phase 46
- Related: ADR-0060 (material files), ADR-0058 (versioned RON), ADR-0008 (no non-portable float ops)

## Context

Material work needs a picture to look at and a reference to compare a GPU pass against, before any shader exists, without a window or a GPU adapter.

## Decision

1. **Sheet file (LAB-01).** `*.sheet.ron`: `(version: 1, materials, columns, rows, resolution, camera, lights, sky, supersample, tiling, exposure, materials_dir)`; only the first five are required. Unknown fields, a wrong version (reported first), more materials than cells, resolution outside 16..4096, more than four lights, negative or non-finite values and non-plain material names are typed `LabError`s; the text is capped at 64 KiB. Materials fill cells row-major; spare cells stay black.
2. **CPU renderer (LAB-02).** `conventional_3d::lab::render_sheet` ray-traces one unit sphere per cell, each with its own pinhole camera on `+z` (`distance`, and `fill` = fraction of the short cell side the sphere spans). Shading is GGX with Schlick-Smith visibility and Schlick Fresnel for directional lights (irradiance = colour x intensity), a two-colour sky for diffuse and specular ambient (Lazarov's analytic environment BRDF, a reflection lookup blurred by roughness), emissive, exposure, ACES (Narkowicz) and sRGB encoding. Spherical UVs (`u` around y, `v` from the north pole, `tiling` repeats of 2 x 1 per sphere), bilinear wrapped sampling, 2x2 supersampling. The normal comes from the normal map when there is one, otherwise from the height gradient (`height_scale`); parallax is not done.
3. **Portable arithmetic.** Only IEEE `+ - * /`, `sqrt`, `floor` and comparisons on `f32`: `atan2` is a polynomial, the sRGB table comes from bisection, `(1 - x)^5` is multiplied out. No `sin`, `exp`, `pow`, `powi`, `mul_add`, so the same sheet gives the same bytes on every platform; tests check determinism and structure, not a hash.
4. **CLI (LAB-03, LAB-04).** `cargo run --release -p conventional-3d --example material_lab -- --sheet F --out PNG` or `--material NAME [--size N] --out PNG`, with `--materials DIR` overriding the folder (default: the checked-in starter set). No window, no GPU, no `wgpu` or `winit` anywhere in the crate. Exit 0 on success, 1 on a sheet, material or write error, 2 on a usage error.
5. **Placement (LAB-05).** Everything lives in `extensions/conventional-3d` (module `lab`, example `material_lab`, sample `assets/sheets/starter.sheet.ron`); the crate gains the `ron` and `serde` dependencies. `docs/images/material-sheet-starter.png` is the sample output.

## Alternatives Considered

- Reusing the GPU path for the first picture: needs an adapter and has no shading model yet.
- Triangle meshes: spheres are analytic, exact and enough for a material preview.
- `powf`/`sin` for the curves: faster to write, but results differ in the last bit between platforms and would block exact comparisons.

## Consequences

- No labels, shadows, image-based lighting from files, parallax, anisotropy or clearcoat; the sky is two colours.
- One thread; the 1200 x 800 sheet takes about a second in release and much longer in debug.
- The Phase 47 GPU pass is compared against this image within a tolerance, not bit-exactly.

## Evidence

`lab::tests`: sRGB table against the curve, `atan2` error, background black and centre lit with the key-light side brighter, determinism, metal/roughness/height each change the image, empty cells black, one case per sheet error class, the shipped sheet loads all six materials. CLI exit codes were run by hand.
