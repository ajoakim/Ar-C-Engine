# ADR-0105: Village building kit and demo app

Status: accepted (Phase 90, VIL-01..VIL-04)

## Context

The first demonstration scene needs houses, a church, a mill and props. No modelling tool (Blender, Sculta) is installed and the engine must not depend on one.

## Decision

- `conventional_3d::kit` generates the geometry in Rust: a `MeshBuilder` (quads, cuboids, beams, extrusions, lathes), buildings and props from specifications and seeds, a tiled terrain. A model is a `Parts` map from `Surface` (plaster, timber, stone, thatch, tile, plank, iron, window, ...) to a lit mesh, so each surface takes its own PBR material. Output is deterministic; the same specification gives the same bits.
- `apps/village-demo` (an app, so R7 holds) owns the layout (`world`), the surface materials per weather (`look`), assembly into render items and instance batches (`build`), the dusk sky (`sky`), the scene (`scene`) and the headless renderer (`headless`). The `village` program renders named shots to PNG or opens a window.
- Geometry can later be exported to GLB with a sidecar (ADR-0104); it is not exported yet.

## Not done

- No interiors for houses other than the tavern, no animation or physics yet, no LOD for the kit meshes, no wind.

## Consequences

A scene is rebuilt from code on every start (about a second in release). The kit stays small and procedural; fidelity is that of boxes, beams and lathes.
