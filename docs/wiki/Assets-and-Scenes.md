# Assets and scenes

Asset sidecars (`<file>.asset.ron`: SPDX licence, author, source, generator, attribution) are checked by `asset_licences`; headless GLB generation is in [docs/content-pipeline.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/content-pipeline.md) (ADR-0104).

## Assets

The `assets/` folder holds authored content shared by the examples: `models/` (`.glb`), `materials/` and `blender/` (headless scripts that build checked-in models); the starter and scanned materials live in `extensions/conventional-3d/assets/materials`. Names are lower case `[a-z0-9_-]`. See [assets/README.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/assets/README.md). Pool data is in `extensions/physics/physics-demo/assets/pool`.

- **Material files**: `<name>.material.ron` plus a folder of PNG maps, typed errors on load (ADR-0060). `import_material` converts an ambientCG-style pack and writes a licence sidecar (ADR-0066).
- **Models**: glTF/GLB through the `gltf` crate; GLB models in the lab, a procedural cube if import fails (ADR-0007, ADR-0063).
- **Asset graph**: `AssetGraph` and `Lifetime` in `engine-assets`: cycle-rejecting dependencies, dependencies-first closure, release by lifetime class, once-only post-load hooks (ADR-0059). `ManagedAssets` drives residency from the graph (ADR-0064).

## Scenes

`engine-world` has a versioned, size-capped RON scene file with an exact `World` round trip (hierarchy, f64 transforms, frames, metadata), typed errors and a format marked unstable (ADR-0058). `load_scene_checked` reports every missing asset at once (ADR-0064).

## Runtime variables and hot reload

`engine_core::Vars` gives typed variables with ranges, change observation, a per-user RON layer, an `ARC_VARS` override and a `help/list/get/set/reset` interpreter (ADR-0056). Shader hot reload validates with naga, swaps pipelines inside a wgpu error scope and keeps the old pipeline on any error; `ARC_SHADER_RELOAD` enables a watcher (ADR-0057, ADR-0065). Details: [docs/sdk-usage.md](https://github.com/ajoakim/Ar-C-Engine/blob/master/docs/sdk-usage.md).
