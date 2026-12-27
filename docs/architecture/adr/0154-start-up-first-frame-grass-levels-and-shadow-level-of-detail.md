# ADR-0154: Start-up, the first frame, grass levels and shadow level of detail

Status: accepted (v1.41)

## Context

v1.40 measured a 21 s start-up (materials and textures 8.2 s, town geometry and upload 12.5 s), a first presented frame of 155 to 190 ms (pipelines built on first use) and a GPU-bound 1080p tour (13.4 ms GPU on average, 21 ms at the 95th percentile) whose slow frames are the far shadow cascades redrawing instance buckets.

## Decisions

1. Start-up, root causes: `world::built()` called `buildings()` (the whole layout, regenerated) for every point the meadow mask asked about; the layout is now built once (`OnceLock`, `&'static [T]`). The sRGB conversions of the PBR mip chains used `powf` per texel on one thread; they use a 256-entry and a 255-threshold lookup (bit-identical, test `the_lookups_equal_the_formulas`) and the three chains of a material are built on three threads. Wall bakes (`texgen::WallWear`) run their rows on all cores (`par_rows`; each row depends only on its index, so the bytes are the same on any thread count). Photograph sets are decoded concurrently. Nothing drawn changed.
2. First frame: `App::warm_up_frames` (default 0, the village 3): `run_app` draws zero-step frames before the first window event, so pipelines exist before the user sees a frame. No wait was added (`no_wait_guard` unchanged).
3. Shadow level of detail: `InstanceBatch::shadow_lods` (up to 3 proxies with a world error) and `ShadowSettings::lod_angle` (radians, default 0 = off). A far sun cascade draws the proxy of largest error whose error over the distance of the nearest receiver it serves (`ShadowFrame::nearest_receiver`) is at most the angle (CPU twin `shadow_lod_choice`). The GPU instance cull keeps one kernel; the proxy's index count and first index are patched into the indirect arguments by 4-byte buffer copies. Only sun cascades; the camera pass and local shadows never use a proxy.
4. Grass tufts are three-level `LodBatch`es (12 blades, 5 twice as wide, 2 six times as wide; blades times width constant), so the camera pass and the shadow proxies share them.
5. The village sets `lod_angle` to 96 screen pixels (`scene::SHADOW_LOD_PX`); `--no-shadow-lod` restores v1.40 drawing.

## Findings and honest limits

- With the same 6 px rule the camera uses, a proxy almost never qualifies in a far cascade (about 0.5 % of triangles). The proxies' errors are conservative bounds (sum of level errors times the largest instance scale); the real shadow difference is far smaller. The angle was therefore chosen empirically. 1080p renders at sun 35 and 8 degrees against `--no-shadow-lod` (aerial, vineyard, square): 24 px (x4): max 13 of 255, mean at most 0.01; 96 px (x16): max 30, mean 0.32 in the worst shot, differing pixels where grass and tree shadows soften; at the dusk default sun no difference at all (instance shadows are invisible there). This is a tolerance chosen by looking, not a proof of equivalence.
- Effect at 1080p (same session, `--bench`): shadow-cascade row 3.14 to 2.25 ms on average and 8.8 to 4.1 ms at the 95th percentile; total GPU 12.9 to 12.1 to 12.5 ms. Sustained fps rose from 58.2 to 60.9 (v1.40 binary) to 58.4 to 63.3 (this tree): the ranges overlap; the shadow saving is outside noise, the frame rate gain is small. At 720p nothing moved (84.3 to 85.6 either way); the CPU phases grew by about 0.1 to 0.2 ms (the grass levels are selected each frame).
- Aerial main pass: fewer grass triangles (29.1 M to 27.2 M per frame) did not lower the instanced draw (about 1.9 ms either way): that draw is bound by instance count and fragment work, not triangles. Not fixed here.
- Start-up: 21 s to about 8 s (setup phases in `--bench`). Remaining: trees about 1.8 s, buildings 1.1 s, meadow scatter 1.3 s, statics upload 0.7 s.
- First frame: with 3 warm-up frames the first eight real frames in a window were 97.5, 69.9, 11.1, 10.1, 45.9, 10.1, 9.7 and 13.7 ms (v1.40: 155 to 190 ms for the first). Two frames of 70 to 100 ms and one of 46 ms remain (first use of the far-cascade redraw and the first real update); not removed.
- A frame in one 1080p run showed a 400 ms hitch (run 2 of this tree, once in 3000 frames); not reproduced in the other runs, not explained.
