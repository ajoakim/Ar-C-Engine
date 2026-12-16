# ADR-0117: Aged plaster from procedural layers over the photographs

Status: accepted (Phase 108)

## Context

The plaster of the v1.19 village was the clean, saturated photograph, a uniform tint per house. The references show muted, stained, streaked plaster.

## Decision

`look::age_plaster` rewrites the albedo of every plaster set when the material is built: the saturation drops to 0.85, periodic value-noise blotches (damp) and long vertical streaks (water running from sills and eaves) darken it and pull it towards grey-brown. The noise wraps over the tile, so the texture still tiles without a seam. The tints of ochre, beige and rose were raised a little because the blue shade neutralises yellow.

## Not done

A dirt gradient at the foot of a wall and streaks tied to windows need world-space information in the lit shader (the kit vertices carry only position, normal and UV, and the texture repeats every few metres), so the layers are generic weathering, not placed. Moss on stone bases is the existing crevice blend (`blend_crevices`) for the stone set.
