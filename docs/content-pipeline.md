# Content pipeline

How models and textures get into the repository, and what each committed file must declare (ADR-0104).

## Sidecars and licences

Every committed media file under `extensions/conventional-3d/assets` (`glb`, `gltf`, `bin`, `png`, `jpg`, `ktx2`, `hdr`, `exr`, `wav`, `ogg`) has a sidecar `<file>.asset.ron` next to it:

```ron
(
    licence: "CC-BY-4.0",              // SPDX id from `asset_sidecar::KNOWN_LICENCES`
    author: "Name",
    source: "https://example.org/..",  // or the repository path of the generator
    generator: "blender 4.2 headless", // "hand-made" when there is no tool
    attribution: "Name, CC BY 4.0",    // required unless the licence is CC0-1.0 or MIT OR Apache-2.0
)
```

A material map folder (`assets/materials/<name>/`) is covered by its `source.ron` instead (ADR-0066). `cargo test -p conventional-3d --test asset_licences` fails for a media file without a sidecar, a sidecar without a file, an empty field, or a licence outside the list. Adding a licence means adding it to the list with a line in ADR-0104; share-alike and non-commercial data stay out of shipped assets (the planetary rule, ADR-0034).

## Headless GLB generation

Models are written to GLB without an editor:

- **In Rust**, from the procedural meshes (`conventional_3d::procedural`, `foliage`) with a few lines of JSON and a binary chunk: see `tests/support/mod.rs` (`textured_cube_glb`, `glb`) and `tests/support/gltf_pbr.rs` (a cube with every PBR map). The ignored test in `tests/gltf_import.rs` regenerates the committed cube.
- **With Blender in the background**, for authored models: `blender -b -P export.py` where the script builds or loads the scene and calls `bpy.ops.export_scene.gltf(filepath="model.glb", export_format="GLB", export_yup=True)`. Blender stays an external tool; nothing links to it. A tool under the GPL (for example Sculta) is the same: run it, commit the GLB it writes with the licence of the model, never link it.

After generating: write the sidecar, run `asset_licences`, import the file once (`import_gltf_slice`) to see what the importer keeps (ADR-0102 lists what it ignores), and look at it in a picture (`gpu_materials` shows how).
