# Phase 155 summary: tree variety and wind

`TreeKind::Cypress` and `TreeKind::Elm` join the species; the village adds elm groves, cypress round the terraces and outskirts, and a second poplar layer by the vineyard (cypress LOD simplification keeps ratios 0.7 and 0.45 so a thin tree never collapses to a lone cone). Wind is a vertex displacement with a CPU twin in `engine-render::wind` (parity row), carried in the PBR uniform (`PbrMaterialDesc::sway`) and the frame uniform (`PostSettings::wind`), default off, `--wind <0..2>` in the village (default 1).

Short: no bark sway, no sway in the shadow map, fixed direction.
