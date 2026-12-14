# Rendering

![A planet limb rendered through the HDR chain](images/limb-with-sun-glint.jpg)

## Layers

`engine-render` holds the render scene, extraction, the render graph and the `RenderBackend` trait, with no GPU types. `engine-render-wgpu` implements it on wgpu 30; its offscreen and software-adapter constructors drive the image tests. The render graph schedules the whole real frame with per-pass timing (ADR-0034). Optional GPU capabilities are negotiated in one place with CPU fallbacks (ADR-0028, ADR-0035).

## What the general renderer has

| Area | ADRs |
|------|------|
| Lit meshes, materials, glTF import | 0007 |
| GPU-driven instancing, indirect draws, depth-pyramid occlusion | 0036 |
| Directional, point and spot lights; cascaded and contact shadows | 0037 |
| Clustered lights, local light shadows, ambient occlusion, probe ambient | 0038, 0039 |
| TAA, temporal upscaling, order-independent transparency | 0040 |
| Tone-map operators, colour grading, histogram exposure | 0041 |
| Generic atmosphere, compute-built tables, aerial perspective, froxel fog | 0042, 0043 |
| PBR surfaces in the lit path: GGX, clear coat, normal and ORM maps | 0080 |
| Instance scatter, foliage meshes, mesh level of detail | 0099, 0100 |
| Image-based lighting (SH irradiance, prefiltered specular) | 0101 |
| glTF PBR materials and emissive on import | 0102 |
| Water plane in the post chain (CPU twin) | 0103 |
| Shader hot reload for compute and render pipelines, with an error overlay | 0057, 0065 |

The planetary extension supplies planet atmosphere parameters, clouds and the real sun through the same generic interfaces (ADR-0022 to ADR-0027).

## The PBR path

`Resources::create_pbr_material` builds a material from base colour, normal, ORM and factors; the lit WGSL pass does GGX specular, clear coat and sun shadows. The pool window uses it for felt, walnut and phenolic balls ([Physics and Pool](Physics-and-Pool)). The shader is compared with its CPU reference in `engine-render-wgpu/tests/pbr_gpu.rs` on hardware and on the software adapter.

## CPU twins

Every GPU path in this engine has a CPU implementation that is the reference. The material lab has a threaded CPU renderer with a BVH ([Material Lab](Material-Lab)); the planetary GPU kernels have CPU builders and are compared word by word; the pool pictures are CPU ray traced. The GPU is held to the CPU, not the other way round. CPU twins avoid float operations that differ between platforms (no `powi` or `log2`; a test, `banned_ops.rs`, enforces it).

## GPU generation

Terrain decode, detail, colour and cell kernels run on the GPU with CPU fallback, budgets and non-blocking uploads (ADR-0044 to ADR-0049). The end-to-end measurement showed no win, so every GPU generation path is off by default (ADR-0050).

## Diagnostics

An in-process span ring and a profiler panel (ADR-0055), the F3 diagnostics overlay (ADR-0018) and the F1 settings menu are described in [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md).
