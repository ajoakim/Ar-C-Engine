# ADR-0165: Oriel side panels fought their own posts (coplanar faces), a coincident-face audit and an oriel flicker pass

Status: accepted (v1.45)

## Context

A user flying the village windowed saw, at tour times 0:40.7 and 0:54.7, the dark timber side panel of an oriel (the box on the first upper storey with a pyramid cap and glass facets) hatch and "switch between wood and brick" while moving, and shimmer on a balcony wall. The suspect was the rigid-bay change (ADR-0159); it was not the cause. `--flicker` did not cover the view, and the metric cannot see it on every adapter: on the Intel Arc B580 the two fighting faces resolve the same way every frame (a stable winner), so a still or a slow pass shows nothing; on the AMD RX 6700 XT (RADV) the winner changes with the sub-pixel position of the camera.

## Cause

`kit::town::oriel` built a plaster cuboid and, for each side, a timber post `x = ox - hw .. ox - hw + 0.1` (and the mirror) running the whole depth and height. The post's outer face is the plane `x = ox - hw`, exactly the plaster cuboid's side face, same way round: two materials, one plane, overlapping over the whole 0.75 x 1.7 m side panel (about 1.3 m2). The depth test cannot order them, so every pixel picks plaster or timber by rounding. The bottom had the same fault (plaster bottom, post bottoms and the bottom plate all at `y`, facing down, seen from the street looking up). The canted `bay` and the balcony do not have it: their timber beams are centred on the facet plane or stand off it by 3 cm.

Tracing it: the audit below found the oriel's side faces first (`Plaster/TimberRed`, normal -x, 0.11 to 0.24 m2 per triangle pair) among a long list of hidden coincident faces inside the house; the rig render confirmed it.

## Decisions

1. **Geometry, not depth bias.** The oriel's plaster body now stops 7 cm inside the top and bottom plates, and the posts (between the plates, 14 cm in from top and bottom) stand 3 cm proud of the plaster sides. No face of one surface shares a plane with a face of another that can be seen. No polygon offset, no depth bias.
2. **A coincident-face audit.** `town::tests::no_two_faces_of_a_front_attachment_lie_in_one_plane_and_overlap` builds 10 seeds x (oriel, bay, balcony) houses, finds every pair of triangles of different surfaces facing the same way, within 2 mm of one plane and overlapping by at least 0.025 m2 (clip of one triangle by the other), keeps the pairs that something can see (the ray along the face normal is clear for 4 m, so floors, roof underlays and faces inside walls do not count) and that lie in front of the wall, within 1.8 m either side of the attachment, and asserts there are none. Run against the old oriel it reports the oriel's side panels, pairs of 0.11 to 0.24 m2 each (`Plaster/TimberRed`, normal -x); on the fix it is clean. Its limits are in the section below.
3. **An oriel pass in `flicker.ron`** (pass 5; the green house on the west side of the square, camera 5 m away and 2.2 m up, `roi` over the timber side panel). `the_shipped_path_loads_with_a_window_per_pass` now expects 6 passes.

## Evidence

AMD RX 6700 XT (RADV, Mesa 25.2.8), `village --flicker default --size 1280x720 --flicker-max 0.03`, share of window pixels with a second difference over 6 levels:

| | pass 0 to 4 | pass 5 (oriel panel) | result |
|---|---|---|---|
| before (old oriel geometry, same build otherwise) | 0.0012, 0.0101, 0.0009, 0.0074, 0.0105 | **0.2749** | exit 1: 0.2749 over the 0.03 limit |
| after | the same | **0.0109** | pass |

Intel Arc B580 (development PC): 0.044 before and after (the flower box in the window; the panel itself is stable there), which is why the shipped `roi` is the panel only and the check is authoritative on the AMD rig. Pictures viewed (flicker_5 and its second difference times 16, cropped): `docs/images/adr0165/oriel_side_before_amd.png` (green plaster and timber taking turns inside a jagged outline over the whole panel, the difference solid white) and `oriel_side_after_amd.png` (clean timber, the difference black; the flower box foliage moving in the wind is left in the window and is the 0.011). Frame time, `village --bench --bench-frames 1500 --size 1920x1080` with the fix: AMD RX 6700 XT 16.35 ms per frame sustained = 61.2 fps (floor 55 kept); Intel Arc B580 17.47 ms = 57.3 fps. `scripts/village-shards.sh check` and clippy (`-D warnings`) of conventional-3d and village-demo pass.

## Honest limits

- I could not tell from the report which oriel the user was looking at (my poses from `walk.ron` at 40.7 s and 54.7 s did not show an oriel clearly, and the live timer is wall time while the camera follows simulation time). The fix removes the fault from every oriel; the view reproduced is the one on the square. The balcony shimmer ("balcony wall") was not reproduced: the audit finds no coincident pair on the balcony's rails, floor or posts, and the balcony shares the oriel's wall; if it persists after this, give the exact seconds again.
- The audit is scoped to what stands in front of the wall (oriel, bay, balcony, 2 mm, 25 cm2 per triangle pair). Whole-house runs report many more coincident pairs that are mostly invisible (floors and ceilings inside the house, timber plates over plaster at storey lines facing down, stone courses against wall plaster, a door head soffit against a bay corbel: 6 cm deep) and were not individually cleared; at the wall plane itself (windows, boxes, frames, courses on plaster) coincident faces remain by design in places (a `Course` or frame whose face is within 2 mm of the plaster) and were not audited. The threshold hides slivers: a coincidence under 25 cm2 per triangle pair passes.
- The shipped flicker pass shows the fault only on an adapter whose tie-break moves (the rig); on Intel it passes vacuously for this fault.
- The wall-attached windows' timber, shutters and boxes were not part of the audit's region; the audit would not catch a z-fight on them.
