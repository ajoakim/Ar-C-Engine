# Street walk v2: consolidated defect list (4 reviewers, every frame opened at full size)

Frames are `frame_NNN` of `village --tour-frames apps/village-demo/assets/tour_street.ron --size 1600x900`
(master 0dfe3e9). Severity B blocker, M major, m minor. Causes were inferred from pixels; verify in code.

## Area A: terrain, paths, seams, UV continuity (geometry of the world)
- B 129/130: dark flat wedge on the ground and a floating stone box at a wall foot (leftover geometry).
- B 117: black rectangular blocks and a brown shape at lower right (unknown prop clipping the camera).
- B 093/095: path ribbon ends in a raw wooden edge, loose slab, grey-green patch tears through; stairs are cobble strips on risers, tread/kerb mismatch and gaps. Make path, treads, risers one consistent mesh.
- B 091: hard-edged bright green grass rectangle on the cobbles; grass mask must be trimmed by the path footprint.
- M 005/004: gate passage has grass strip, no paving; cobbles stop abruptly. Continue paving through the arch.
- M 118/119/129/060/056/041: cobble apron ends at a hard rectangle onto dirt; grass/terrain meets walls in a hard straight line; kerb floats over grass; water band (091/094/132) has no shoreline.
- M 089/097/098: kerb "T" junction with gaps and floating ends.
- B 109/018/019/012/034: wall warp shears courses and UVs (vertical sliver crack at 109, melted-wax course tilt at 018/019, stretched columnar stone at 034, mismatched seam at 012). Cap the warp or apply it before UV projection; share one world-anchored UV per wall.
- B 059-065: gate tower front looks like a draped curtain: stretched UVs, vertical streaks, swirl (bulged corbel/vault mapped with planar projection). Re-UV per face / world-space triplanar.
- B 036: facade is vertical strips of different stone scale (per-panel UV origin differs).
- M 018/019/021: straight dark seams across plaza cobbles; floor texture changes at arcades (025/026/028).
- M 112: stray stone pillar stub between two doors; M 121/130: ledge floating at corner; M 129: buttress box with no foundation.

## Area B: clipping, fittings, glass, fountain, signs (details on buildings)
- B 116/138/140: drainpipe and lantern bracket pass through window shutters and glass; M 140: ivy through a window pane; 068 lantern bracket clipped by plank wall. Extend the audit to catch pipe/bracket/ivy vs opening volumes (R35-style).
- User-reported: a hanging banner stuck in a wall (old village); R35 only covers hero-lot cloth/signs. Extend to bunting strings and stall awnings; verify no cloth intersects walls.
- The WP6 agent loosened the audit (placed-lot COPLANAR overlaps under 5 cm2 not counted, 14 iron-on-timber patches; merchant subject unroofed with 5 unlocated COPLANAR findings). REMOVE that loosening: find and fix the cause.
- B/M 080/082/084/106/107/012/044/040: lit window panes misaligned or partial (thin strip, mixed lit/dark panes, huge saturated yellow panel), interior shows a flat pink wall: unify the emissive plane to the full glass rect, give the interior card real depth.
- M 112/128/074/100/064: blank hanging signs and shop signs: use the WP3 emblem atlas; chains must attach. Door lintel without keystone (064); door surrounds floating with seams (112); doors/window boxes/shutters/lanterns identical (110, 113, 136).
- M 099/101/016/041/068: rod poking out of roof eave, balustrade clipped by stair wall, floating lantern rod (016), fence rail out of tower wall, handrails floating above steps (047/049/050).
- M 021/024/032/033/050: fountain jets are black wires (use a translucent water ribbon/particles), moss band is a flat green ribbon, bowl pattern like a decal.
- M 058: roof moire; 038/009-011/065/070: oriel corbel lattice moire and hard stair-step silhouettes; 076/104: diamond-hatch moire on beams/stone (normal map tiling or aliasing: fix at root).
- m 006/007/008: firewood black with no end grain, oversized square posts; downpipe black with white polka/rust blotches (008, 010, 035, 078, 109): lower contrast/scale.

## Area C: wall surfaces, decals, plants, props (lived-in)
- Doodle decals: huge looping crack lines, bell-shaped outlines, hairlines on blank white/green gables (045-047, 053, 074, 075, 077, 078, 097, 104) and a round scalloped brown patch with moire (007, 009-011), a grey oval patch (030/031): replace with hard-edged plaster-loss patches showing the layer beneath, scaled realistically, with variants (size/rotation/shape), concentrated at corners/sills/base rather than random mid-wall; remove pen-line cracks or make them tiny and real.
- Blank walls: large gable walls (013-015, 034, 035, 045, 135, 137, 141, 000-003 salmon houses, 006/007 pink wall tops): add windows, shutters, beams, rising damp, patches in mismatched plaster, drainpipes etc. as the brief's hero types allow; the end walls read as stage backdrops.
- Plaster reads as wood: round brown knot dots and scribbles (013-031, 035): leave texture to the materials agent; here only fix decal/placement logic.
- Props repeat identically: crates, barrels, benches, grass tufts, plaster patches, window boxes. Vary rotation, tint, scale, arrangement; contact shadows via placement on cobbles/kerb.
- Plants: topiary is faceted blobs with repeated leaf decals and flat pink "mushroom" flowers (082/083/085/090/103/132/137); meadow flowers flat hexagon discs lying level (108); grass tufts spiky, glossy, oversized, hard cut-out edges (048/119/029); trees low-poly cut-paper cards (008, 119). Raise quality using WP4 plant builders (smoother, more leaves, bent stems).
- m 032/027: jagged rock chunk and pale flat polygonal mountain at the horizon look like cut-outs.

## Not in scope here (other agents)
- Stone and plaster TEXTURES (fibre streaks, scale, relief/bump, uniform cobbles, lived-in wear): materials follow-up on branch wp1b-relief.
