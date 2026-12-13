# ADR-0074: Physics demo render path

- Status: accepted
- Date: 2026-12-12
- Requirement/Phase: PHY-04 / v1.11 Phase 58
- Related: ADR-0073 (physics extension), ADR-0007 (extension isolation), `cargo xtask check-deps` rule R4

## Context

Physics scenes need pictures (reviewed PNGs now, a pool table later). The mature renderer for materials and lights is the lab in `conventional-3d`, but extension families may not depend on each other (R4), `physics-core` must stay render-free, and the core must not learn about physics.

## Decision

- `physics-core` outputs data only: `World::debug_draw()` returns `DebugDraw` (lines, spheres, oriented boxes, planes, contact points with normals).
- A second crate in the family, `extensions/physics/physics-demo`, turns `DebugDraw` into pixels with a small CPU ray tracer (spheres, oriented boxes, planes, one light, hard shadows, 2x2 supersampling, lines and contact markers on top) and writes PNG with the workspace `png` crate. It depends on `physics-core` and `png` only: no GPU, no SDK, no `conventional-3d`. The example `physics_frames` writes the review sheet (`docs/sdk-usage.md`).
- A live window (Phase 62) will feed the same `DebugDraw` to `engine-sdk` and `engine-render-wgpu` public APIs (permitted: extensions depend on the SDK). Nothing in this ADR commits to promoting lab pieces into a shared crate; revisit only if pool materials need them.

## Alternatives Considered

1. Depend on `conventional-3d` for rendering: forbidden by R4 and the canary.
2. Render through `engine-render-wgpu` now: needs a GPU adapter (CI skips on paravirtual ones), meshes and shaders for three primitives, a large cost for a debug picture. Postponed to the live window.
3. Put the rasteriser inside `physics-core`: couples the simulation to imaging code and a `png` dependency, against ADR-0073.

## Consequences

- Headless, deterministic images on every CI platform; the renderer is a debug view, not a material renderer (no textures, no PBR).
- Any future physics scene gets pictures for free through `DebugDraw`.

## Evidence

`physics-demo/tests/frames.rs` (ball falls between frames, identical bytes on a repeat run, PNG round trip) and the reviewed `docs/images/physics/falling_ball_sheet.png`.
