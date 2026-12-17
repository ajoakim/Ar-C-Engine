# Phase 119: Alpha-masked shadow casters

`shadow_mask.wgsl` and `CasterKind::Masked` / `MaskedInstanced` (ADR-0128): the shadow pass of a glTF `MASK` material samples the base-colour alpha and discards below the cutoff, for plain draws and instance buckets, through one path for the cascades and the local atlas. CPU twin `alpha_test_passes`; GPU check in `conventional-3d/tests/gpu_alpha.rs`. Morph-layout casters stay solid (recorded).
