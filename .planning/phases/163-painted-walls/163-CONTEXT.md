# Phase 163: painted walls, soft chips, stone, quoins and a cornice

Goal: saturated painted plaster with irregular smooth chips that show grey and warm stone, a stone quoin and cornice band, a wider palette (ADR-0145).

## Decisions

- `texgen::WallWear` (the weathering, once per photograph and shade) and `WallPaint` (`Photo(tint)` or `Paint(linear colour)`); `look::wall_paint` holds the paints; the wall materials carry only the building's tone factor.
- Chip mask: soft edge (field window 0.055, was 0.01), a 36-cell ragged layer, a second field of small chips. Stone courses in linear light, never multiplied by the paint.
- Town kit: quoins in courses of 0.4 m (0.5 and 0.3 m wide in turn) and a stepped Ashlar cornice on plain plaster faces; `Surface::PALETTE` has ten entries (blue, ochre, rose twice).
- Courtyard: the grey photograph's colour cast no longer reaches a wall (only its luminance), and the white lime plaster is a warm white; the dirty look was the photograph's colour plus a 0.7 compression of its stains.
