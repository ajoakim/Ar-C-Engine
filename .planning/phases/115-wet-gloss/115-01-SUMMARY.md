# Phase 115: Wet gloss

The lit path already reflects the prefiltered sky probe; the wet cobbles were too rough to show it. `look::wet_gloss` scales the roughness channel of the paving's ORM map to a third (floor 0.06) in `--weather wet` (ADR-0123). The wet street shows a bright sky sheen towards the horizon. Not built: screen-space reflections (buildings do not mirror), puddles.
