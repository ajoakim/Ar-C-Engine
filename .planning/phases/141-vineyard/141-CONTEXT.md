# Phase 141: vineyard (context)

Goal (VIN-01): the vines of docs/images/village/vineyard.png are dark green boxes on terraces; make them read as vine rows (posts, wires, leafy canopy, colour variation, grapes) at a reasonable cost.

Decision: `kit::vine_row` builds a hedge of leaf cards (the graded `TreeLeaf` texture, a brightness band per row), three iron wires, timber posts and a few grape bunches (`Surface::Grape`); rows are merged into the static meshes. ADR-0140.
