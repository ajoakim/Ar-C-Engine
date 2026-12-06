# 25-06 Summary: ADR, docs and gate

ADR-0037, docs/sdk-usage.md (SceneState lights/shadows, basic_scene and planetary flags,
ARC_SHADOW_PNG_DIR) and docs/limitations.md updated; the xtask docs policy test passes.

WARP finding: the first draft of the lit shader crashed the WARP shader compiler (illegal
instruction at pipeline creation, image_diff tests) because of dynamic vec4 indexing
(`splits[k]`, `texel[c]`), a conditional second cascade tap and loops around the compare taps.
Fixed by `at4` select chains, 9 unrolled taps and evaluating both cascade taps unconditionally.
All 11 image_diff tests now pass on WARP.
