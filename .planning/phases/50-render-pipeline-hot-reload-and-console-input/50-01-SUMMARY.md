# 50-01 Summary

Shipped:
- Render pipeline hot reload for the table pipelines (lit, unlit, LDR and HDR), atomic swap, old pipelines kept on a naga or wgpu error.
- Kernels built from concatenated files reload; `ARC_SHADER_RELOAD` accepts a directory list; `WgpuBackend::{watch_shaders, poll_shader_reload}`, `ComputeRunner::{watch_shaders, poll_shader_reload, shader_notes}`.
- Lab live viewer: compute pass and quad pipeline reload, redraw on edit, errors in the title and overlay; `LabViewConfig::shader_dirs`.
- Tests on hardware and WARP; the software-adapter skip of the kernel swap test is removed.
- ADR-0065, amendments to ADR-0057, docs.

Gaps: HOT-02 console widget not done (no platform text input); OIT, shadow caster, post, fog, AO, TAA and grade render pipelines still restart-only; the lab live test uses the best adapter for the compute pass.
