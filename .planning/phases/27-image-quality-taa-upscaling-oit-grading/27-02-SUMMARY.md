# 27-02 Summary: Histogram auto-exposure

Requirements: GRADE-02

`histogram.rs` CPU twin, `exposure-histogram`/`exposure-reduce` compute kernels, `fs_state` pass, grid-meter fallback without compute; `exposure_hist_gpu` tests (GPU vs CPU L1 = 0 up to edge samples, fallback frame equals grid frame).

Commit: feat(27): luminance-histogram auto-exposure as compute passes with a CPU twin and a grid-meter fallback (GRADE-02)
