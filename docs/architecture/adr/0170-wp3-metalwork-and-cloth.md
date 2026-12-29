# ADR-0170: WP3 metalwork and cloth builders

Status: accepted (village redesign WP3; not yet wired into any scene, that is WP6)

## Decision
`kit::metal` and `kit::cloth` build the street furniture as real geometry in the wall-local frame
(wall plane z=0, +Z out, +Y up): round gutters and downpipes (hopper, clips every ~1.2 m, shoe),
forged brackets, tapered post lamp and caged wall lantern with chain, hanging signs with chains,
door hardware, a window grille, awnings, banners, bunting and washing lines (smooth sine-fold
cloth grids, two-sided). `texgen/emblems.rs` paints the ten sign emblems from signed distance
fields: one 256 px cell each, hard edges with one pixel of anti-aliasing, chipped paint.

## Notes
- Pipes, gutters, hoppers are `PaintedIron`; clips, brackets, straps, cages and chains are `Iron`.
  Glass, Fire, Soot and Bark have no WP1 look yet and render as the fallback.
- Sign boards: front is `SignBoard` with UV 0..1 over one whole emblem cell (R29); the emblem
  identity is chosen by material or by `emblems::cell_uv`, not encoded in the geometry.
- The post lamp has no chain; the wall lantern does (7 links, 25 mm).
- Extras beyond the brief: `window_grille`, `washing_line`, finials.
- Rules added: R11 drainage, R15 lantern glazing and flame, R29 sign UV, R30 cloth not flat,
  R31 bunting sag 8-12.5 percent of span.
- Known weak spots: door latch is crude; pretzel and barrel glyphs are simple.

## Verification
Unit tests per builder, the registered audit (`tests/street_metal.rs`, no findings), and the
ignored `render_wp3_closeups` renders (CPU rasteriser) to `docs/village-redesign/img/wp3/`.
