# 02 Detail rules: the street-level checklist

Every asset is reviewed against this list before merge. Rules marked [T] must be an automated test
(a `#[test]` over the CPU mesh or texture, no GPU needed); the others are checked in the close-up
shots. "Close-up" means 0.5 m and 1 m from the surface at 1920x1080, 70 degrees vertical FOV, where one
metre is about 770 px at 1 m and 385 px at 2 m.

## A. Existence and scale

- R1 Every object has one named real-world counterpart and a size inside the table in 01 section 6. [T] for doors, windows, pipes, barrels, quoins (bounds check by `Surface` and kind).
- R2 Every object is made of a believable material (a `Surface` that exists in 03). Nothing is "a coloured box". A flat-colour surface is allowed only for glass backs, soot and water.
- R3 Door leaf 0.95 to 1.15 x 1.95 to 2.15; arched head allowed above 2.15 only as stone surround. [T]
- R4 Nothing ends in mid-wall. Every beam, pipe, bracket, sill, cornice, quoin and shutter either (a) meets a structural element (corner, floor line, eave, ground, another beam), (b) has a visible finish (cap, boot, finial, wall plate), or (c) is hidden by one. Audit [T]: for every part, each free end must be within 2 cm of another part's surface or tagged `Terminal::{Cap,Shoe,Finial}`.
- R5 No unsupported floaters: signs, lanterns, flower boxes hang from or sit on a bracket/ledge that is in the mesh. [T] (bottom of each tagged part within 2 cm of a support part).

## B. Windows

- R6 Window stack, outside to in: sill (stone or oak, 6 to 8 cm proud, 10 degree slope, drip groove) -> frame with a 0.12 to 0.20 deep reveal (jambs, lintel or arch) -> casement leaves with 4 to 6 cm stiles and a 1.5 to 2 cm rebate -> glazing bars/leads 2 to 3 cm wide dividing 4 to 12 panes (quarries or rectangles per R7) -> glass with dark reflective surface -> an interior box: floor, ceiling beam, back wall 0.9 m behind, one emissive warm patch and a silhouette item (shelf, curtain, beam). [T] each window has >= 4 panes, bar width 1.5 to 3.5 cm, reveal depth >= 0.12, a sill, and an interior box.
- R7 Pane sizes 0.10 to 0.28; no pane larger than 0.30 on a timber-frame house. Big shop windows only with transom lines every 0.3 m.
- R8 Lit windows use at most 6x the surrounding wall's luminance at dusk (not the 15 to 20x seen now); luminance varies per pane +-12 percent and per window 0.7 to 1.3 (candle versus lamp). One window in four is dark glass reflecting sky. Some windows ajar (one leaf rotated 15 to 40 degrees), some curtained (curtain = cloth mesh with weave texture, not a plane).
- R9 Stone dressings are small and regular: quoin 0.30 to 0.45 x 0.22 to 0.30, 3 cm proud, alternating long/short in a vertical run; each stone has its own colour index (R19). Never more than 0.5 m on a side. No texture pattern larger than one stone is ever mapped on one stone (its texture is its own surface, tiled at 400 px/m).
- R10 Shutters: slatted or boarded leaves with 3 iron straps and hinge pintles; closed ones have a gap of 2 to 4 mm to the frame; open ones lie against the wall with shutter dogs. Both leaves present.

## C. Metalwork, drainage, brackets

- R11 Pipes: round section 12 to 16 sides, dia 0.09 to 0.11 (downpipe) and half-round gutter 0.12 with end caps, hangers every 0.9 m (gutter) and wall clips every 1.2 to 1.5 m (pipe), standoff 3 to 4 cm; a collar/socket every 1.8 to 2.0 m (0.12 dia, 5 cm tall ring); rainwater head (hopper 0.18 x 0.18 x 0.22 with a stamped date) where the gutter meets the pipe; bottom ends in a shoe bend 0.12 m clear of the wall and 0.15 above a gully grate or splash stone. Never tapered to a point. [T] clip spacing and ends.
- R12 Material of iron: dark charcoal paint, albedo 0.03 to 0.07 linear, roughness 0.45 to 0.6, non-metal; worn edges and rusted wall clips: bare metal (metal 1.0, albedo 0.45 to 0.55, roughness 0.3 to 0.4) on 10 percent of the area, and rust (0.25, 0.10, 0.04) only at joints and below clips. Pipes are not shiny smooth: normal map has seams (a vertical joint every 1.0 m) and dents.
- R13 Brackets: flat bar 3 x 12 mm to 6 x 20 mm, scroll with >= 24 segments per curl, riveted heads (hemispheres at 8 mm), joint spacing along the wall <= 1.5 m for a sign, two fixings per bracket (plates 0.08 x 0.08 with 4 rivets). Chain: links 25 mm, torus 8 x 6 segments or flat ring; two chains per hanging board.
- R14 Doors: oak boards 0.16 to 0.22 wide, 3 to 4 cm thick, with three horizontal ledges on the inside seen at the gap, strap hinges (iron, 0.5 to 0.8 m long, tapered ends with a flare), a ring or latch handle, keyhole plate, threshold stone worn dished 2 cm. Textured with grain running along the boards. [T] board count >= 4.
- R15 Lamps: wall brackets for street lanterns (2.6 m); post lamps only at the square edge and bridges, base plinth, fluted cast column, crown, glass cage with iron frame (8 sides, 16 for the finial). Flame/glow is a small emissive core, not the whole cage.

## D. Wood and UV

- R16 UVs are isotropic in metres on every wood surface: 1 m on U equals 1 m on V along the face, grain runs along the longest edge of the part, end grain gets its own UV rectangle. Cones, arch ribs and turret skirts use planar-by-length UVs on the developed surface (unroll the cone). [T] texel aspect ratio of every triangle on a wood `Surface` within 0.7 to 1.4. (Fixes D7.)
- R17 Beams are not a repeated texture window: each beam picks a random offset and a flip of the grain tile (the kit already hashes an offset).

## E. Plaster damage and wall surfaces

- R18 Plaster loss is real relief with hard edges. A patch has (1) a 2 to 4 cm step to the layer beneath, built either as geometry (patches >= 0.3 m: the wall is two layers, the outer one with holes extruded from patch polygons) or as a baked normal/height step (patches < 0.3 m), (2) an edge: 3 to 8 mm chamfer, a light chalk lip, a dark undercut shadow line 1 to 2 px wide (never a blur), (3) a ragged outline: polygon with 12 to 30 vertices, octaves of noise at 1 cm and 5 cm, (4) the exposed layer is a different material with its own albedo, roughness, normal (lath and daub, brick, rubble), full-frequency (not blurred), (5) damp halo only on the *plaster* around the hole, as a 5 to 12 cm band with a hard outer edge, (6) flakes: a few 1 to 3 cm fragments on the ground below. [T] baked mask edge width <= 2 texels at the target density. Banned: smoothstep width over 3 texels on any mask that crosses a material boundary.
- R19 Per-stone variation: every stone/sett/brick draws its own hue/value from a palette seeded by its integer id (never by flood fill of a photograph). Range for stone: value +-18 percent, hue +-6 degrees, plus a tilt of the joint colour and a per-stone grain direction. A stone surface fails if the standard deviation of per-stone mean luminance is under 0.05 or over 0.2 (computed in a CPU test on the baked albedo). [T]
- R20 Rising damp: a 0.3 to 0.9 m band at the plinth with a *hard upper salt line*, darker only on stone and plaster, never a cloud. Moss lives at the foot and under sills, as a breakup of 1 to 4 cm tufts in crevices (colour mask by crevice depth), not blotches.
- R21 Large walls have 3 scales of variation: 4 to 8 m (repainted bays, patched courses), 0.5 to 1 m (stains below sills, rust streak under a clip) and 1 to 5 cm (grain, chips). The existing 9-cell fbm has only the first and last; add streaks and the sill-aligned ones. No more than one big patch per 5 m of frontage.
- R22 Joint lines in plaster: render edges at 6 to 8 m (day-work joins) as 1 mm lines, the skirt where limewash ends (a horizontal line at 1.3 m on some houses: a tarred or darker plinth band).

## F. Texel density budget (pixels per metre at 1:1, mipmapped, anisotropic 8x)

| Surface class | Target px/m | Tile (m) at size | Relief | Why |
|---|---|---|---|---|
| Cobbles (street) | 400 | 2.56 @ 1024 | height + POM 3 cm | a sett is 10 to 14 cm = 40 to 56 px; the bar the rest must match |
| Ashlar/rubble wall | 400 | 3.0 @ 1200 (use 1024) | normal 1.5 cm | stones 0.25 to 0.6 m -> 100 to 240 px per stone |
| Quoin/lintel stones | 500 | own tile 1 m @ 512 | normal | close to the camera |
| Plaster | 250 | 4 @ 1024 | normal 3 mm | grain only; large features come from damage geometry |
| Plaster damage bake | 500 | per wall, 2 m x 2 m panels | height step | hard edge <= 2 texels = 4 mm |
| Timber (beams) | 400 | 1 @ 512 (isotropic) | normal 2 mm | grain visible at 1 m |
| Doors/planks | 400 | per leaf, 1 m x 2.2 m at 512 x 1024 | normal 3 mm | |
| Roof tile | 250 | 2 @ 512 | normal | tiles 0.18 x 0.30 -> 45 px |
| Slate | 250 | 2 @ 512 | normal | |
| Iron | 400 | 0.5 @ 256 | normal | rivets, hammer marks |
| Cloth | 350 | 0.25 @ 128 | weave normal | threads 1.5 mm |
| Sign boards | 300 | per sign, 0.6 x 0.7 at 256 x 256 atlas cell | | emblems, text-free symbols |
| Leaves | 600 | card 0.08 m @ 64 px per leaf, atlas 1024 | alpha cutout | leaf-shaped alpha |
| Grass/ground | 150 | 4 @ 512 | | seen from the edge |

Budget: 18 street-level classes at about 6 MB each (albedo + normal + orm, 1024^2 average, mips included) is about 110 MB; mark the three biggest (cobbles, ashlar, plaster) as 1024^2 BC-less RGBA8, the rest 512. Measure with the existing material prebake and fail `qa` if resident textures exceed 150 MB.
[T] a test samples the baked texture in a 10 cm window at the declared tile and checks px/m by dividing texture size by tile (guards a texture accidentally mapped over 10 m).

## G. Foliage

- R23 Real geometry where the camera can be within 3 m: stems (tubes 8 sides, 1 to 3 cm), branches, and leaves as a 2-quad folded card with leaf-shaped alpha (tapered point, midrib, serrations), 6 to 9 cm for ivy, 3 to 6 cm for rose/hedge, 12 to 20 cm only for plane/chestnut. Cards are allowed (and expected) at leaf level, but never an opaque diamond/square.
- R24 Ivy: attaches to a wall plane: leaves lie flat within +-35 degrees of the wall, overlap like shingles (50 percent), stems every 15 to 30 cm with node clusters, 150 to 250 leaves per square metre, dark upper/light underside, density thins to a fringe 0.3 m at the edge; never sticks out more than 6 cm from the wall. No flowers on ivy.
- R25 Rose/climber: leaves compound (5 leaflets), 4 to 6 cm, blooms 4 to 6 cm cup-shaped (3-ring petal mesh, 10 to 14 triangles), canes lashed to wall nails (small iron nails visible).
- R26 Potted shrubs: volume = 3 to 5 branch clusters, 400 to 800 cards, leaves 3 to 5 cm, three texture variants per plant, per-card tint +-12 percent, normal bent outward for shading. Pots: terracotta with rim, saucer, 24 segments, drip stains; vary size 0.25 to 0.45 dia, planting position by doorstep clusters of 1 to 3 (never a regular row).
- R27 Grass: no strips along walls; grass only in cracks (tufts 5 to 12 cm, 12 blades) at wall foots and kerbs, plus the meadow outside the wall.
- R28 Window boxes: box with slats 1.8 cm and a dark soil top, with stem-based cascade (trailing strands 20 to 40 cm), 3 plant species.

## H. Signs, cloth, small items

- R29 Signs are painted boards: oak plank grain, a border line 2 cm, a procedural emblem (SDF glyph atlas: key, pretzel, bottle, boot, scissors, loaf, barrel, crown, fish, anvil), a chipped paint pattern, 3 cm thick with bevelled edge, hanging on two chains from a bracket (R13), weathered at the bottom edge. A blank board is a failing asset. [T] every `sign` mesh has a texture ref to an emblem cell.
- R30 Cloth: weave normal, hems 2 cm, folds modelled as geometry (sine fold amplitude 2 to 5 cm, 8+ segments), edge fringes on awnings, awning sags 3 to 6 cm between ribs, stripes are woven (±2 percent colour jitter per stripe), wind sway only through the vertex shader (existing). Laundry is garments (shirt, towel, sheet) with a hanging crease, not a rectangle; limit 1 line per street.
- R31 Bunting: triangles 0.18 x 0.28 with catenary sag from a rope 8 mm, per-flag fold, colours from the 8-colour palette; no more than one string per street and never on a straight line at the same height as the lamps.
- R32 Barrels and round props: 24 or more segments (barrel) and 16 (hoops as proper torus segments 3 cm wide, flat); pots 24; lamp column 16; turret cone 32; fountain 48/32/48 (ADR-0167 kept). Silhouette angle per segment <= 15 degrees for anything within 10 m of a walkway. [T] minimum segment counts by tagged prop (ADR-0167's `segment-minimum` test extended).
- R33 Hay, sacks, crates: sacks with tied necks and slumped bottoms, bales with twine bands, crates with slat gaps and corner battens.

## I. Placement and composition

- R34 No regular rows: pots, crates, barrels follow clusters of 1 to 3 with 3 to 9 m between clusters; they sit against walls or doorsteps and never on the centreline of a street under 7 m wide. Street lamps never on the walking line (wall brackets instead).
- R35 Every door has a threshold step or stone, worn; every facade meets the cobbles with a kerb or plinth and a visible 0.1 to 0.2 m paved gutter; downpipes drain to a gully.
- R36 Each 6 m of frontage holds >= 4 distinct reads in the 0 to 4 m band (e.g. door + step, window + box, bracket + lantern, bench, bay, pipe, sign, shutter, stack of firewood).
- R37 Colour: facade saturation capped by the material table in 03; no two neighbours of the same hue; lit windows are the brightest elements by design but under 6x (R8).

## J. Review protocol

- R38 For each new asset, produce the 0.5 m, 1 m and 2 m close-up and the in-context 5 m view. A reviewer answers the six questions of `docs/qa/visual-qa.md` plus: "does anything end in mid-wall", "is any detail blurrier than the cobbles", "is any texture visibly larger than its object".
- R39 A defect found in the acceptance walk that is not in this list is added here with a test where possible, before the fix.
- R40 No asset passes on a contact sheet alone: 0.5 m shots are opened at full size.
