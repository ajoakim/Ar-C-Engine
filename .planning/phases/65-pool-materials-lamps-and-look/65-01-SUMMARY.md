# 65-01 summary

Done (LOOK-04..07, ADR-0081).

- `physics-demo/src/looks.rs`: tiling felt (height from three octaves and grain, normal and roughness maps), the walnut scan (`assets/pool/wood066`, CC0), 1024 x 512 ball maps with smoothed numerals and a roughness map, cushion rubber, flat colours; 4 unit tests.
- `live.rs`: every table piece is a real-size box with metre uv (grain along the longer face side), PBR materials for cloth, rubber, wood (clear coat 0.7), slate, pearl, balls (clear coat 1.0), three shadowed warm spot lamps over the table, dim cascaded sun, contact shadows, AO, ACES with bloom, 96 x 48 sphere mesh.
- Rendered offscreen on the software adapter and looked at: wide view (`docs/images/physics/pool/live_wide.png`) and close view of the rack (`live_close.png`). Seen: felt weave and nap at close range, readable numbers (10, 5, 4, 7, 14), stripes with sharp band edges, one sharp highlight per lamp on every ball, wood grain with a varnish streak on the near rail, contact shadows under the balls. First render was overexposed with a flat mint cloth; lamps lowered and narrowed, cloth darkened. Still visible: aliased rail edges (no TAA), plain lump-shaped cushion jaws at the pocket mouths, a black room, no ball-on-ball reflections.
