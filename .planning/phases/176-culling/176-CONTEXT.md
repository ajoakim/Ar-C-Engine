# Phase 176: culling

What the profile found (ADR-0149): every shadow layer (4 cascades and up to 24 light faces) drew every item and every instance of the scene, whatever the layer could see, and the scene pass drew every item, however far outside the view. Large static meshes (merged by material, one terrain) have bounding spheres no view misses, so culling would have done nothing for them.

Fix: per-layer GPU culling of instances with the existing cull kernel (one pass per layer, per-layer visible list and indirect arguments), per-bucket and per-draw bounding sphere tests for the rest, camera frustum culling of scene draws, and the village's big static meshes uploaded in 64 m cells. No new shader file; `shadow.wgsl` and `shadow_mask.wgsl` read the instance through a visible list (identity when not culled).
