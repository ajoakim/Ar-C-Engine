# 45-01 Summary

Shipped `Material` PBR fields (engine-render), `conventional_3d::{material_file, starter}`, `gen_materials` example, six checked-in starter materials (about 370 KB), ADR-0060, docs. New deps for conventional-3d: `ron`, `serde` (already in the workspace).

Gaps: maps are not uploaded to the GPU or registered as assets; the lit shader ignores the new fields; the format is unstable.
