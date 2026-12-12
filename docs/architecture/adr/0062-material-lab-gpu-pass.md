# ADR-0062: Material lab GPU PBR pass, relief modes, goldens and live viewer

- Status: accepted (format unstable)
- Date: 2026-12-12
- Requirement/Phase: GPB-01 to GPB-07 / v1.9 Phase 47
- Related: ADR-0061 (CPU reference), ADR-0060 (material files), ADR-0045 (compute programs), ADR-0032 (software-adapter goldens)

## Context

ADR-0061 left a CPU picture to compare a GPU pass against. Phase 47 adds that pass, goldens, a window, and the relief features (normal maps, bump mapping, parallax) that make a material sheet worth looking at. It also fixed a hosted-CI divergence that blocked GPU parity on Windows (GPB-05) and the one platform-dependent golden (GPB-06).

## Decision

1. **The pass is a compute program (GPB-01).** `lab_pbr.wgsl` runs one thread per output pixel and evaluates the CPU function of ADR-0061 unchanged: analytic ray-sphere per grid cell, polynomial `atan2`, wrapped bilinear fetches done by hand from storage buffers (no textures, samplers or texture compares), GGX, two-colour sky ambient, ACES, and the same sRGB table search. It is a `ComputeProgram` (ADR-0045) with five storage buffers (params, materials, packed RGBA8 texels, sRGB table, output); `conventional_3d::lab_gpu::GpuSheet` packs a sheet and its materials and takes the run function (`run_blocking`), so `engine-render` and the extension still name no GPU type. A pass instead of a raster pipeline gives parity by construction (same silhouettes, same UVs, same filter) and avoids the constructs that crashed software compilers. `--gpu` selects it in the `material_lab` example and never falls back to the CPU; the CPU stays the default. `engine_sdk::ComputeRunner` is the new headless blocking runner the example and the viewer use.
2. **Parity tolerance (GPB-02).** The measured result is bit-identical output on the software adapter (WARP, under FXC and DXC) and at most one level on the hardware adapter (Intel Arc, Vulkan) in a few hundredths of a percent of pixels: the operations and their order are identical, only the last bits of `sqrt`, division and fused multiply-add differ. The test bound is every channel within 2, at most 0.02 percent of pixels off by more than 1, mean error below 0.01 level; a negative control (3 percent more exposure, a turned key light, parallax off) must fail it.
3. **Goldens (GPB-02).** The CPU renderer is platform independent, so one CPU golden (`tests/golden/cpu`) compares exactly on every OS including macOS. The GPU image has per-OS goldens (`tests/golden/windows`, `linux`) from the software adapter with the image-diff tolerance (2 of 255, 4 pixels); there is no software Metal adapter, so macOS has none and relies on the CPU golden plus the hardware parity test, which skips on software and paravirtual adapters like the other hardware tests. Goldens never come from hardware. The Windows golden was generated here; the Linux golden is seeded from the CPU image (the GPU image is within tolerance of it) until the CI update job regenerates it from lavapipe.
4. **Relief (GPB-07).** A material file gains `relief: Auto | Flat | Normal | Bump` and `parallax_scale` (0 to 0.25 of the sphere radius, default 0 = off). `Auto` is the Phase 45 behaviour (normal map if present, else bump from the height map), so existing files render as before; `Normal` and `Bump` force one source so a single material can be compared flat, normal-mapped, bump-mapped and parallax-mapped in one sheet (`assets/sheets/relief.sheet.ron`). Tangent-space normal maps are scaled by `normal_strength`; bump mapping tilts the normal by the height gradient scaled by `height_scale` and, new, normalised per unit of texture coordinate so the look does not change with the map size (the starter maps went from 128 to 256 px). Parallax is steep parallax with linear refinement: 16 fixed layers along the view ray in tangent space (depth = 1 - height, view z clamped at 0.25), the texture coordinate interpolated at the crossing, all other maps sampled at the shifted coordinate. The step count is fixed so the GPU loop bound is uniform.
5. **Look.** The default rig is a strong key from the left (4.6) and a weak cool fill from the right (0.28) over a dimmer sky, so every sphere has a dark side; `ambient` multiplies the sky terms (0 = lights only). The starter maps are 256 px (932 KiB for the set). Image-based ambient from an environment file is not done.
6. **Live viewer (GPB-03).** `LabViewer` (`lab_live`) is an `App`: it shows the lab image on one quad drawn with the lit pipeline at ambient 1 and no light, which returns the texels unchanged (tested pixel-equal). `Vars` select the sheet (`lab.sheet`), one material (`lab.material`), the renderer (`lab.gpu`), `lab.exposure` and `lab.ambient`; keys cycle them. It renders on the frame thread when a variable changes and keeps the last good image when a change fails.
7. **Two compiler findings.** (a) FXC folds `(x + 1 + K) < (x + 1)` on `u32` to false, which broke the 64-bit carry of the planetary detail kernel on the hosted Windows runners (GPB-05); the kernel now tests `a > ~b`, the repro and disassembly are in `extensions/planetary/planetary-core/tests/fxc_carry_repro/`, and the WARP skip is gone. (b) wgpu picks any `dxcompiler.dll` on the PATH; a DXC 1.8.2505 build crashed (illegal instruction inside `dxcompiler.dll`, fixed fault offset) while compiling the colour-morph lit pipeline. The engine now defaults the DX12 compiler to FXC, the one CI uses, and honours `WGPU_DX12_COMPILER` for the rest.
8. **Free-flight golden (GPB-06).** The scripted trace is hashed after quantising positions to 1 m and quaternion components to 1e-6, with one golden for all platforms; the test also bounds the drift between a base and a nudged trace at 1e-3 of a quantum.

## Alternatives Considered

- A raster pipeline on a tessellated sphere with a hardware sampler: different silhouettes, a visible u-seam and different filter weights, so a loose tolerance instead of a measured one.
- `textureLoad`/samplers in the shader: texture compares and dynamic taps are what crashed software compilers before; storage buffers avoid both.
- A separate tolerance per adapter: the single bound above holds for all measured adapters and stays small enough to catch any formula error.

## Consequences

- Maps are limited to one storage binding (128 MiB); a sheet is one dispatch, so very large sheets on slow adapters can hit device timeouts.
- Parallax has no silhouette correction, self-shadowing or pole correction; the view-ray search can step over thin features.
- The viewer renders on the frame thread, and every change uploads one texture that is not freed (no texture destroy in `Resources`); a long session leaks a few MiB.
- The CPU/GPU WGSL constants are duplicated and pinned by a unit test.

## Evidence

`tests/gpu_lab.rs`: parity on the software adapter (delta 0) and hardware (delta 1), negative control, relief modes, CPU and per-OS goldens. `tests/lab_live.rs`: the headless viewer shows the lab image (mean diff 0), switches sheet, material and renderer through `Vars`. `lab::tests` and `material_file::tests` for relief, parallax, ambient and validation. `gpu_u64_hash.rs` and the detail parity test under `WGPU_DX12_COMPILER=fxc` and `dxc`. `free_flight.rs`: drift 2.8e-8 m and 5.7e-15 against quanta of 1 and 1e-6.
