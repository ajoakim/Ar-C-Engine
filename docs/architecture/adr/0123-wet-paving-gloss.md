# ADR-0123: Wet paving reflects the sky probe

Status: accepted (Phase 115)

## Context

The lit path already samples a prefiltered environment for specular (`ibl_specular`, ADR-0102), so a surface reflects the sky probe by its roughness and Fresnel. The wet cobbles stayed dull because the material's roughness (photographic roughness map times the wet factor) was still about 0.4 to 0.6, which blurs the probe to a flat sheen.

## Decision

For `--weather wet` the paving's occlusion-roughness-metal map has its roughness (green) scaled to a third and floored at 0.06 (`look::wet_gloss`), so the horizon and sky show in the stones at grazing angles. No new pass.

## Consequences

Wet cobbles show a bright sky sheen towards the horizon. Screen-space reflections were not built: buildings and lamps do not reflect in the street, only the sky probe does (the probe is one sky gradient with the sun, no clouds in it), and there are no puddles (the gloss is uniform over the stones).
