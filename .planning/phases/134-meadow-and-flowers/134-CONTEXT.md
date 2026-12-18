# Phase 134: meadow and flowers (context)

Goal: the meadow is no longer a yellow, tiled sheet. The ground is one tiling photograph (2 m tile) with a single tint; the grass tufts are one palette. References 6 and 8 (looked at in the close-out): saturated mid to dark greens with almost no yellow, dense broadleaf canopy and a ribbed vineyard slope; the flowers and dry patches are this milestone's own idea of breaking the tiling, not read from them.

Decision: split the terrain mesh by triangle into tone buckets driven by a smooth world-space field (several octaves, plus the height), each bucket a material that shares the ground texture with its own tint, so the macro pattern breaks the tiling with no shader change; grass tufts in three palettes; wildflower tufts (stems with coloured heads) scattered through the existing scatter path.
