# Material lab

A headless, golden-testable lab in `extensions/conventional-3d` that renders a sheet of materials on spheres (or a GLB model) with a CPU reference renderer and a WGSL GPU pass.

![Reference sheet: nine CC0 scans](images/material-sheet-reference.png)

## Run it

```sh
# CPU image
cargo run --release -p conventional-3d --example material_lab -- --sheet extensions/conventional-3d/assets/sheets/reference.sheet.ron --out target/lab.png
# GPU pass (never falls back to the CPU; fails without a compute adapter)
... material_lab -- --sheet <sheet> --out target/lab_gpu.png --gpu
# one material
... material_lab -- --material wood066 --out target/wood.png --size 512
# window with a live switcher
... material_lab -- --live --sheet <sheet> [--gpu]
```

Overrides of the sheet: `--threads <n>`, `--filter bilinear|trilinear`, `--environment off|studio|daylight`, `--depth standard|deep|displace`, `--self-shadow on|off`, `--projection latlong|sinusoidal`, `--auto-exposure on|off`, `--preset studio|photo-rim|overcast`, `--labels off|name|source`, `--materials <dir>`. `import_material` turns an ambientCG-style pack into a material folder with a licence sidecar; `gen_materials` writes the procedural starter set.

## Sheets

| Sheet | Picture |
|-------|---------|
| `reference.sheet.ron`: nine real scans, relief, self-shadow, environment lighting | ![reference](images/material-sheet-reference.png) |
| `reference` with the `overcast` preset | ![overcast](images/material-sheet-reference-overcast.png) |
| `starter.sheet.ron`: six procedural materials | ![starter](images/material-sheet-starter.png) |
| `relief.sheet.ron`: normal, bump and parallax variants | ![relief](images/material-sheet-relief.png) |
| `model.sheet.ron`: a GLB model | ![model](images/material-sheet-model.png) |

## Materials

`*.material.ron` plus a folder of PNG maps load into a `Material` with typed errors (ADR-0060). sRGB and linear slots are handled by the loader. The nine shipped scans are CC0 from ambientCG (rock030, bricks059, pavingstones070, clay002, gravel023, rock035, plaster003, wood066, ground037) at 512 px; source and licence are in each `source.ron` and `THIRD_PARTY_DATA.md` (ADR-0066).

## What the renderers do

- Parallax, deep parallax with height-field self-shadow, and ray-marched true displacement of spheres (ADR-0071).
- Trilinear mips from ray-differential footprints, AO, procedural studio and daylight environments with SH9 irradiance and prefiltered specular (ADR-0070).
- Sinusoidal projection (no pole pinching) and metered exposure.
- The CPU renderer runs over `engine-jobs` and is byte-identical for any thread count (ADR-0069).

## CPU and GPU parity

GPU output must equal the CPU image within a measured bound. An earlier 32-level tolerance hid a real divergence: float silhouette tests on edge samples and a cancelling discriminant. The fix was an integer coverage test, and the bound went back to 2 levels (ADR-0068). A separate WARP divergence was the FXC compiler (see [Testing and CI](Testing-and-CI)).

## Visual regression gate

`tests/gpu_lab.rs` draws the reference sheet on the software adapter and compares it with the shared CPU golden, then requires nine named sheet changes to fail the same bound. `scripts/update-lab-goldens.sh` regenerates goldens and writes `target/image-diff/lab-contact-sheet.png` to review. Full description: [visual-regression-gate.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/visual-regression-gate.md), ADR-0072.

Known limits: 512 px scans, no anisotropic filtering, subsurface or bloom, displacement on spheres only (see `.planning/MILESTONES.md`, v1.10).
