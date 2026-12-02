# Quick: master test fixes

Master was red on CI (Test step, three platforms): `streaming_lag` failed deterministically, two
dataset payload tests asserted payload v6 while v7 is written, and a hardware GPU test was stale.

Plan
1. Bisect the `streaming_lag` regression (fast descent max lag 12 > 10, ordinary convergence 22 > 15).
2. Fix the root cause with the bounds unchanged.
3. Update the payload tests to the v7 layout deliberately (keep legacy v6 decode checks).
4. Update the ignored `gpu_color_layout_selects_by_the_interpolated_mask_without_blending` test.
5. Run the complete workspace suite and the gates (fmt, clippy incl. raytracing, xtask, deny, check-deps,
   check-canary, mesh ratio, strict descent gates).
