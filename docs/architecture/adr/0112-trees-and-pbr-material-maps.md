# ADR-0112: Real trees and procedural PBR material maps

Status: accepted (Phases 97 and 98)

## Context

The showcase is about materials, bump mapping and sky lighting, and the v1.17 tree was a sphere on a stick.

## Decision

- `conventional_3d::texgen`: tileable height-field material maps (albedo, normal, occlusion-roughness-metal) for cobbles (with a wet puddle variant), plaster (grain and cracks), clay tiles, slate, timber (grain and knots), bark, ashlar, leaves, needles and iron. The normal, occlusion and albedo derive from one height field so they agree. Tests: relief present, determinism, puddles smoother and darker.
- `kit::trees`: recursive branching tapered trunks (bark mesh) plus leaf cards or needle sprays, for oak, round, poplar, fir and spruce from a seed. Scattered through the existing scatter system with mesh level-of-detail chains.
- `look.rs` gives every surface a procedural map set; `--no-bump` swaps flat normals in for the same-shot comparison.

## Not done

The lit path has no alpha cut-out, so leaves are geometric diamonds with outward-bent normals instead of an alpha-tested leaf texture; leaf and needle masks are therefore not used for silhouettes.

## Consequences

About 18k triangles per broadleaf tree before level of detail; start-up cost is a second or so.
