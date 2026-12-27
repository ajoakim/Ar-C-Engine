# Plan 191-01 summary

- Mechanism built and tested (`shadow_lod_choice`, `nearest_receiver`, GPU test `shadow_lod_gpu`: off equals plain, too-small angle equals plain, culled equals direct, near ground unchanged, proxy shadows differ).
- With the camera's 6 px rule almost nothing qualifies (about 0.5 % of triangles): proxy errors are bounds far above the real shadow change. The village uses 96 px (`SHADOW_LOD_PX`), picked from renders: at sun 35, 1080p, aerial/vineyard/square vs `--no-shadow-lod`: max 21/30/1 of 255, mean 0.12/0.32/0.00 (x16); 24 px: max 11/13/0, mean at most 0.01; sun 8: max 7, mean 0.14; dusk: identical. Diff images looked at: differences are the soft edges of grass and tree shadows.
- Same-session bench 1080p: shadow-cascades 3.14 to 2.25 ms avg, 8.8 to 4.1 p95; GPU total 12.9 to 12.1/12.5 ms; fps ranges overlap (58.2 to 60.9 against 58.4 to 63.3). 720p: no change.
- Grass levels: triangles 29.1 M to 27.2 M per frame; the aerial instance draw did not change (about 1.9 ms): not triangle-bound.
