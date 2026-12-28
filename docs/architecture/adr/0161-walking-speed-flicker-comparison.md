# ADR-0161: A walking-speed comparison of normal and cache-free rendering

Status: accepted (v1.47)

## Context

ADR-0160 measured clean walls at sub-pixel camera steps, so a fault that only shows at walking speed was still unexplained. Suspects: the far shadow cascades redrawn every few frames (stagger, 12-frame cache age, ADR-0153), shadow level-of-detail swaps (ADR-0154), and texture aliasing under motion.

## Decision

1. `village --flicker <path> --flicker-compare` (`flicker::compare`) flies a path twice at 1/60 s a frame, normal and with `shadow_cache` and `shadow_lod` off (every cascade redrawn every frame, no proxy swaps), and per frame inside each pass's window reports the temporal second-difference share of both and the share of pixels where the two pictures differ by more than 6 levels. Camera motion makes the second difference large in both, so the error the caching adds is the difference between the two. `assets/flicker_walk.ron` is the passes of `flicker.ron` at 3.5 m/s (5.8 cm a frame). `--flicker-ss` swaps the reference for a 2x render box-filtered down. The tooling uses existing flags; no engine change.
2. Result (960x540, Intel Arc B580, Vulkan): normal vs cache-free differ in 0.0000 of the window pixels in every pass of `flicker_walk.ron`, and over 1480 measured frames of the whole `walk.ron` (whole picture) the mean share is 0.000001 and the worst frame 0.0005. Both are explained by the code: cascades 2 and 3 are anchored to a fixed texel grid (`anchor_cascade`), so a cached map sampled with its old anchor equals a fresh one; it only goes stale in extent, and `contains` redraws before the view leaves it. The caches cost 4 ms of GPU time in the walk (6.4 against 11.8 ms avg) and nothing visible. The second-difference share at walking speed is 0.05 to 0.78 per pass in both modes: real parallax of textured walls, not a fault.
3. Texture side (`--flicker-ss`): the second difference of the error against the 2x reference is 0.20 on average (0.05 to 0.29 per pass) and does not change with `--detail 0` (0.2012), `--pom 0` (0.2010). The sampler is already trilinear with 8x anisotropy (`pbr_tex.rs`). The difference image shows diffuse noise plus horizontal streaks along course and sill edges, which are the sharper mip a 2x render picks, not a temporal fault; the reference is biased by its own mip choice, so this number is a bisection aid and not a limit. It proves no cause.

## Result and what is not found

No cause of walking-speed flutter was found in the shadow cache, stagger or shadow LOD (measured identical to the reference), nor in detail normals or POM (unchanged by their switches). No fix was made. What remains untested: a lamp flame (11 percent light flicker, ADR-0160), the baked bounce/AO probes, instance LOD pop on brick meshes, and the real display path (window present, vsync, temporal filters of the live app), none of which the offscreen runs cover. A recording of the live window at walking speed is the next measurement.

## Check

`--flicker-compare --flicker-max 0.002` on `flicker_walk.ron` (visual-qa.md, skill): a regression check for the cache and the LOD; it passes on the shipped code and would fail if the cache refit started to differ visibly.
