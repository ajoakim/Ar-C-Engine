# 26-03 Summary: shadowed local lights

- `engine-render/src/local_shadow.rs` (`LocalShadowSettings`, importance selection, cube-face and spot tile matrices, budget 4 lights / 24 tiles), `local-shadows` graph pass drawing every caster into depth-array atlas tiles, WARP-safe four-slot sampling in the lit shader.
- Evidence: point and spot lights darken the floor behind an occluder on hardware (36 vs 60.5 luma) and on WARP at backend level (149 -> 34); the budget keeps only the most important light when `max_lights` is 1; 1000 lights with clusters still shadow the most important one (509 pixels differ).
- Finding: creating the colour-morph lit pipeline crashes the WARP compiler, also at the commit before this phase; `Runtime` GPU tests skip on software adapters (ADR-0038).
