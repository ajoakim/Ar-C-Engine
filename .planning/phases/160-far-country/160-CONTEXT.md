# Phase 160: the far country

Goal: layered haze ridges and a snow mountain on the horizon instead of the grey sea (ADR-0144).

The terrain ends at 260 m. `world::horizon_height` is the terrain's own formula, plus 120 m ridges (700 m wavelength) and 380 m ridges (2.4 km) that grow from the edge outwards, plus a snow massif of 2300 m at (7000, 6000); `horizon_tone` picks forest, rock and snow by height with a noisy snow line near 1500 m. `build::horizon_ring` lays it as one mesh on 320 rays of a square, so its inner edge is the terrain edge, 64 rings out to 40 times the half extent (10.4 km), one instance, drawn with a palette material that has no sway. The atmosphere's aerial perspective hazes it by depth.
