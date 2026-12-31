# Street v2 fix list 4 (frames 001-036 even, 130-141 of render street15)

Confirmed by viewing frames 009, 036, 141 myself. Reviewer claims not confirmed are marked.

1. Stone texture: pale hard-edged L-shaped and rectangular blotches inside single stones (036, 020, 024, 016, 018). Confirmed in 036. Soften or remove the blotch mask; low-contrast noise-modulated tint instead.
2. Course lines wave and kink on curved or corner walls (036 upper rows bend, 018, 030). Confirmed in 036. Lock u to world metres; on curved walls generate u from arc length or tessellate.
3. Castle wall repeats the same course pattern in vertical columns, hard base line with no plinth or grime (141, 139, 130, 131). Confirmed in 141. Add macro variation and a base-of-wall dirt gradient.
4. Plaster flat with identical drip streaks, no wear (137, 139, 026-034). Randomise stain per facade, fade by height, add base grime (fixlist3 item 8).
5. Fountain moss patch is a hard-edged polygon (028, 022); jets are flat ribbons, basin water blown out (028). Soft-edge the moss mask.
6. Lit windows are flat yellow quads (010, 016, 022, 026, 030); frame 139 window has a white sliver and cut-off shutter. Same as fixlist3 item 9.
7. Vault ceiling is bright orange brick unlike the walls, no AO (022, 024); arcade floor shifts to cool violet.
8. Verge is a uniform olive carpet with a hard straight kerb edge (131-141, 018). Scatter tufts, blend edge.
9. Lantern falloff: reviewers rated frames 007-009, 132-136 as clipping. Frame 009 looks acceptable to me (warm pool, texture kept); not a priority, check 132-136 only.
10. Shadow-side fill weak, frames 001-004 flat (reviewer, unconfirmed by pixel values).
