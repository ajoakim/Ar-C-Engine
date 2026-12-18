# ADR-0136: Wall weathering as a texture mask

Status: accepted (v1.25)

## Context

v1.24 drew wall weathering as thin ragged polygons lying 1 to 2.5 cm off the plaster (ADR-0135). That version had crisp edges, no orientation input and no per-building albedo, and the milestone audit marked WTH-01 not met. The references (facades in the Rhine and Franconian towns) show a tone that differs from house to house, damp and algae at the foot, rain streaks, plaster that has fallen to show brick and more green on a shaded side.

The lit path gives a fragment only the interpolated normal and UV and one texture set per material: no vertex colour, no building or wall identity, no ground height. A shader mask could not know which wall it is on. The placement step (`build.rs::add`) knows the building, its yaw and the height of every vertex over the building's ground.

## Decision

- `texgen::weathered_wall(src, period_m, shade, seed)` bakes a plaster photograph (at most 512 px, slightly desaturated) into a lookup table of a whole wall: 2 x 2 tiles, columns are the distance along the wall (periodic over 9.144 m), rows the height above the ground (the ground is the bottom row). The mask holds a low-frequency tone, rising damp, moss and algae near the ground (reaching higher and denser when `shade` is 1), rain streaks as narrow columns that grow stronger higher up, fallen plaster showing courses of brick with a darker damp rim, a recessed edge in the normal map and a darker occlusion rim. Colours are factors over the photograph (the surface tint is multiplied afterwards), so a blue wall gets a bluish brick, not a different material. Deterministic; the CPU is the only implementation (no shader, so no parity row).
- `build.rs::split_walls` runs at placement for the seven plaster surfaces of buildings with photographic sets. Faces whose world normal is nearly horizontal get wall-space UVs: `u` is the distance along the wall (up x normal, seen from outside) plus a per-building offset, `v` the height over the building's ground, both over the period; above the period the height mirrors back so a tall gable stays plain plaster. Faces looking north (-z) are drawn with the shaded bake. Other faces keep their UVs. Statics are keyed by (surface, `Variant`).
- `look.rs` uploads one wall texture per photograph, shade and material roughness and makes `WALL_TONES` (6) `Material`s per surface and shade over it, each with a value (0.85 to 1.1) and a red-blue hue factor, so a building takes one tone chosen from its position. Tone materials share the texture, so they cost no upload.
- The geometry weathering of ADR-0135 is removed (`weather`, the damp-band cuboids, `PlasterMoss`, `Stain`); the stone footing of one house in three and the window-aligned rain streaks of ADR-0134 remain geometry.

## Consequences

- No shader changed: no new CPU twin, parity row or golden. The pool, lab and planet pictures are untouched.
- A wall is mapped by world-space distance, so a long wall of one building shows the 9.144 m bake once and then repeats it; the buildings differ by offset, tone and shade.
- Not met: streaks aligned under every sill and soot around chimneys need wall layout (window columns, roof geometry) the bake does not know; the streaks are columns anywhere on the wall, the sill streaks of ADR-0134 are still geometry, and chimney soot is not drawn. Orientation is two-state (north or not), from the face normal only, not from the sun.
- Cost: a plaster photograph appears in eight bakes (four sets, two shades) of 1024 x 1024 x 3 maps (about 96 MB of GPU memory) beside the photographs themselves; the bake is cached per process. A wall is at about 112 texels per metre where the tiling photograph gave about 224.
- A wall's mirror above 9.144 m stretches the texture on very tall gables.
