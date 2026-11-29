# 16-02 SUMMARY (G-02)

Done. ADR-0028. Flag `--gpu-cull` (default off).

Delivered: compute framework (capabilities, async readback ring, cull kernel with CPU twin, `run_cull_kernel` probe, timestamp `gpu_cull_ms`, CSV columns `gpu_cull_ms`, `cull_total`, `cull_visible`); batched per-draw uniform upload and redundant-state skipping (default on).

Numbers (Arc B580, `flight.path`, 60 Hz real-time replay, mean per frame, procedural):
- Per-draw uniform upload: 0.99 ms before, 0.08 to 0.09 ms after (a real, CPU-only win).
- `--gpu-cull`: kernel 0.011 ms GPU, but draws submitted rise from 237 to 731 per frame (the CPU test no longer removes any), scene encode 0.10 to 0.26 ms, `queue.submit` 0.98 to 1.69 ms, GPU scene pass 0.28 to 0.49 ms: a net loss, so it stays off.
- Kernel scaling (kernel vs CPU twin): 240 items 0.012 vs 0.0016 ms; 2000: 0.013 vs 0.013; 20000: 0.019 vs 0.136; 100000: 0.040 vs 0.70.
- Parity: GPU equals the f32 twin on 24000 seeded items (0 differences); against the exact f64 test on 10500 real hex cells: 0 wrongly culled, 28 extra kept (0.27 percent); rendered descent frames (6 captures, 640x360) are pixel-identical with and without GPU culling (viewed; the descent starts over open ocean, so the images show horizon and sea only).
- Stage times on this shared machine vary 10 to 30 percent run to run; the uniform win is far above that and the cull loss shows in every stage.

Next (not done): pooled buffers plus multi-draw-indirect is what makes GPU culling pay.
