# Street walk v2: second review pass (master 47b8462, 142 frames, 4 reviewers, full size)

Render: `village --tour-frames apps/village-demo/assets/tour_street.ron --size 1600x900 --out <dir>`;
the reviewed frames are in J:/Development/street3/frame_NNN.png. Causes below are inferred from pixels.

## Owned by the stains agent (branch fix-d-stains), do not touch
- X1 ink-like stain cards (window-box drips, dark blobs, dagger streaks, vase silhouette): 010 014 015 018 021-023 025 026 030 031 032-034 036 048 050 052 060 073 075 077 091 105 106 111 113 114 116 138 140.
- X2 white/green "paper strip" plaster-loss rectangles at wall bases and beside windows: 043 045-047 056 074 076 077 111 114 115 120 134-136.
- Stone dark vertical bars through blocks and mortar: 012 016 020 028 036 080 084 104; fibre streak noise in stone; door step streaks (116).

## Group E: UVs, seams, walls (geometry and UV continuity)
- Quoins, jambs, door surrounds, stoops, voussoirs with vertical-streak/stretched UVs and diagonal "bowtie" mitre seams: 038 039 041 044 057 060 064 068 110 112 116 120 140.
- Mismatched texel density at arch/pier/tower: 005 006 028; wall pieces with different course heights meeting at a seam: 012 060 068; gap between buildings with a dark lattice strip: 060; cap seams on parapet piers 004; gate tower band pattern 001-003.
- Town wall and end walls: flat repeated panels, uniform crenellations, no buttresses/windows (129 130 137-139 141 127 135); tall blank plaster walls (006 017 034 035 113 131); hard grass/cobble rectangle edges (127 129); stone pillar block with a different texel density at wall base (129 130).
- Arcade vault ceilings flat cream with no stone texture (025 026 028): blocker for 028.

## Group F: fittings and details
- Roof rings/moire on dark slate (058 059 061): course risers alias in shading; fix at root and verify with and without --no-bump.
- Sign cards: flat bright amber/orange rectangles with no frame/thickness (061-066); pub sign flat plank with red disc (027 029 030).
- Corbels/oriel undersides: dark stacked boxes with sharp edges (007 008 011 070).
- Moss: uniform lime-green stripes/dashes in joints and a flat saturated green ribbon at the fountain base (024 032 033 049 057 064 065): drive by AO/height/facing/wet, vary colour.
- Fountain: translucent jets, bowl faceting, water flat (019 021 024 033).
- Downpipes: hard black solid, floral/paint print, stop abruptly at ground (042 051 077 078 107 131 136); floating handrails with no posts (047 049 050); shutter/lantern details; window glass flat black with no reflection (020); sacks smooth white lumps (022 023 025); open barrel end solid black (123).
- Ivy and rose cards flat on walls; ivy vs window frame (140) with an audit rule.

## Group G: ground, props, camera, nature
- Frame 109: camera clipping into a huge dark plank (door/beam): find the prop/geometry and move it or the tour key; add a near-geometry check on tour keys.
- Dirt path polygons and barn: dark flat quads with hard outlines floating on grass (089 090 117-119 129 130); barn unlit flat (117-119); water flat with no ripples/foam/depth (132 094); dark broken polygons on grass near the stairs (089 090).
- Frame 082: dark grey slab through a shuttered wall (clipping geometry or unshaded plane).
- Grass tufts and flowers still flat saturated cards (037 048 056 108 132); kerb grass strip neon yellow-green (007 008 014 054 057); tree and pine crowns faceted stacked cards (008 118 119 120 129); topiary/shrubs dark glossy leaf cards with pink flower cutouts (083 085 103 132); pergola beams intersect topiary (083 085 101 103).
- Props too clean/aligned: crates, barrels, benches, logs (log ends dark/tarry): vary yaw/tilt/wear (X5).

## Working, do not break
- Door ironwork and wood grain, plank doors, window bars/reveals/interior, shutter paint wear, cobble colour variety, arch interior (102), lamp light, bridge/stairs (097), pass-1 fixes (gate tower UVs, grass-on-cobble, kerbs, shoreline).
