# ADR-0171: WP2 facade parts and the eight hero buildings

Status: accepted (village redesign WP2; not wired into any scene, that is WP6; `town.rs` stays the fallback)

## Decision
`kit::facade` builds wall parts in the wall-local frame (x along the wall, y up, z=0 the outer
plaster face): `window` (frame, reveal, sill, glazing bars or lead cames, panes, interior room box,
curtain), `door` (planks, ledges, strap hinges, step), `shutter` (planks, hinge straps), `wall`
(two layers: a core plus a plaster skin with real hard-edged patches exposing lath, daub, brick or
rubble, with relief), `quoin`, `jetty` (stepped corbels), `frame` (timber studs, rails, braces) and
`bay`. `kit::damage` places the patches. `kit::hero` assembles the types A-H (burgher, merchant,
narrow, inn, Rathaus, gate tower, church, mill) from them plus WP3 metal and WP4 plants.

## Notes
- Glass: lit windows leave most panes open so the emissive `Interior` room shows; about one pane in
  four is `GlassDark`. Unlit windows glaze every pane.
- Wall bulge follows ADR-0159: windows and doors are rigid boxes under `town::warp`; patches keep
  a margin from openings. Heroes clear `Meta` after warping.
- Audit subjects are built unwarped and without a roof (declared fittings stay valid). Registered
  checks: R6 windows, R14 doors, R18 damaged walls, R10 no retired surfaces.
- Budgets: hero A about 46k triangles (< 60k); a 14-lot mixed street about 0.65M (< 1.2M).

## Known limits
- The frozen `town::roof` fails audit F for Tile/Slate (about 840 degenerate-UV triangles per gable
  roof) and its gable truss creates coplanar timbers. Not loosened; roofs are left out of the audit
  subjects. WP6 or the owner of `town.rs` must fix it before heroes are audited roofed.
- Verification pictures are flat-albedo CPU renders (`docs/village-redesign/img/wp2/`), not the GPU
  path with textures and lighting.
- Not built: passage option for the narrow house, pointed lancet hoods, church lancets are small.
- Back faces (CPU render check, all 8 types x 3 angles): none left on WP2 walls. Remaining ones are the
  frozen `town::roof` (Tile/Slate slopes, gable end faces seen through slits), WP4 hedge cards, WP3
  metal fittings, and a sliver seen through a lit window at a very oblique angle.
- `town::warp` leaves faces that look at the house's middle unsplit, which opened cracks beside
  studs and beams; `townhouse::finish` therefore splits every non-roof face (1.5 m) before the warp.
- The Rathaus arcade vault springs at the arch crowns and is a shallow segment (0.14 m rise).
- Not tested: quoin block size (checked in renders only).
