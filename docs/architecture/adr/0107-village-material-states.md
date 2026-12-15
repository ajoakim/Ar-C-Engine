# ADR-0107: Material states in the village

Status: accepted (Phase 92, VIL-07)

## Context

The material state system (`physics-materials`: wetness, heat, burnt) existed for bodies; the village needs the same states on buildings, cobbles and ground.

## Decision

- `village_surfaces.ron` adds plaster, thatch, tile, stone, cobble, ground and cloth to the starter library. At setup every kit surface gets a PBR material per state: `Weather::Wet` sets wetness 1 on all (colour factor and roughness factor from `Surface::look`, applied to the tint and the roughness of the material), `Weather::Snow` adds the `Snow` surface on roofs and a lighter matt paving and ground, and the barn uses a `burnt = 1` set (char albedo, extra soot, no lit panes). `MaterialTable` is append-only, so all variants are built once at setup, one weather per run.
- `--weather dry|wet|snow` selects it; the `barn` shot shows the char.

## Not done

- No rain, puddles or drying over time, no snow falling or drifts, no per-instance state (grass and trees keep one look), no state change at run time (the physics props show wetness through the script host in Phase 93 only as numbers).

## Consequences

Wet is a subtle change at dusk (darker, glossier cobbles); snow and char read clearly in the pictures.
