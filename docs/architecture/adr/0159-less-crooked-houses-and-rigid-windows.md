# ADR-0159: Less crooked houses, and windows that stay true

Status: accepted (v1.45)

## Context

The houses of the village (ADR-0152, `kit::town::warp`) lean, bow, pillow and sag so that they read as old. The design was liked but too strong, and it bent everything with the wall: every vertex of the finished house moved by its own displacement, so a window frame became a parallelogram or a curve, its glass tore into shards in a bay, and a door frame went through the plaster. A crooked wall with a true window reads as old; a crooked window reads as a modelling error.

## Decision

1. **Amplitude.** One constant, `kit::town::CROOKED = 0.45`, scales every term of the first design: the pillowing (`TownSpec::bulge`, 0.08 to 0.2 m becomes 0.036 to 0.09 m; the bay house of `buildings.rs` 0.12 m becomes 0.054 m), the lean (0.008 per metre of height), the bow of the long walls (0.09 m), the ridge sag (0.04 to 0.14 m plus a 2.5 cm ripple) and the ridge skew (up to 0.55 m). The shape of each field is unchanged; only its size is. Tuned by eye from the street, the three-quarter and the grazing close-ups, not from a number.
2. **Rigid parts.** `warp` takes a list of `Rigid { at, lo, hi }`. `wall_face` records one for every window and door (the box of every vertex its builder added: frame, surrounds, glass, bars, shutters, sill, box and plants), `townhouse_body` one for a bay and one for an oriel; they are moved with the wall's yaw and shifts into house coordinates. Every vertex of the house (any surface) that lies inside a box moves by one offset, the whole warp (bulge, lean, bow, skew, sag) evaluated at the part's `at` point (the middle of the window on the wall surface; a door follows its wall's foot, where the walls do not move). Normals are left alone. A part is therefore translated, never sheared, bowed or tilted: frames are exact rectangles with level and plumb edges, glass is flat, and the plaster inside the box moves with it so the frame stays flush with the plaster at its edge. Outside the box the wall bulges as before, so the plaster pillows round the window.
3. **Overlap.** A vertex inside two boxes goes with the nearer `at`, which depends on position only, so faces that meet stay joined.
4. **Bonus fix.** A door of style 1 had its timber frame and its stone jambs end at the same depth (z-fighting that the bulge had hidden); the timber is now 1 cm proud.

Not rigid, and still warped: dormer and gable windows (they sit in the roof, which sags and skews), balcony and turret windows. Walls, beams, tiles and plaster all still move.

## Tests

`windows_stay_exact_rectangles_in_crooked_walls` (every pane's four corners move by the same vector, at a bulge of 0.2 m, 15 seeds, and the walls do carry the panes); the amplitude-dependent assertions of `walls_bulge_...` use their own 0.2 m. Before and after pictures: street, three-quarter and grazing views and the close-up set were rendered on the AMD rig before and after and looked at side by side.

## Limits

The plaster is cut into 1.5 m triangles, so the wall near a window follows it only through the vertices at the opening's edge; with the amplitudes above the wall and the frame differ by an estimated 1 cm at the outer surround (not measured), against 3.5 cm of relief. A much larger `bulge` on a hand-built spec can sink a surround into the plaster.
