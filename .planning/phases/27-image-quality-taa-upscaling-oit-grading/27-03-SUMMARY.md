# 27-03 Summary: Weighted blended OIT

Requirements: OIT-01, OIT-02

`oit.rs` CPU references, accumulation and resolve passes, `RenderBackend::set_transparent`, runtime partition; `oit_gpu` tests (GPU vs CPU resolve 0.65/255, order independence, depth test) and `taa_gpu::oit_composes_with_taa`.

Commit: feat(27): weighted blended OIT with CPU references, depth-tested accumulation and resolve graph passes (OIT-01, OIT-02)
