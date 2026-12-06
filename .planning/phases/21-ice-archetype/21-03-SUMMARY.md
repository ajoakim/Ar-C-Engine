---
phase: 21-ice-archetype
plan: 03
status: complete
requirements: [ARCH-03]
---
# 21-03 Summary: ice palette, specular, app

- `palette_rgba8_ice` and `planet-palette-ice` in `palette_for`; palette test in `system.rs`.
- Specular (deviation, touches `crates/`): no extension-only path exists because the only glint code is the water branch of the atmosphere composite, and ice (profile atmosphere None) gets the airless forcing that switches the composite off. Added `DirectionalLight.specular` (default 0, validated >= 0) carried in `FrameUniform.ambient.w`, and one Blinn-Phong branch in `main_lit` of `lit_textured.wgsl` (view vector from the camera-relative position). With 0 the output is unchanged: rocky and desert image goldens pass. 14 struct literals got `specular: 0.0`.
- App: `set_generated` Ice arm (the "not implemented" error is gone), `generated_ice` field, specular 0.9, neutral light colour and +0.9 EV exposure for ice, airless forcing from the profile.
- Tests: ice palette, `set_generated` ice with airless forcing, seed-only coverage (seeds 0..64 without an archetype produce all three, each builds the right surface), headless ice run with post.
