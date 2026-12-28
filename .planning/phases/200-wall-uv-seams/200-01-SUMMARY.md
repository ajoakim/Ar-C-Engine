# Summary 200-01

What changed: `build::split_walls` takes the u coordinate from the face direction of the facet (within 30 degrees of a box face), not from each triangle's own normal.

What I saw and measured: Before: patches with straight diagonal edges on the green plaster at 1 m (`c2/green-plaster_0.5m.png`, `dbg_*`); after: continuous plaster (`dbg_fix/c.png`). The cause was not 8-bit quantisation.
