# Phase 187: frame time

v1.39 closed with frames over 16.7 ms (v1.37: 298 of 3000), a 280 ms stall, an unexplained aerial cost and a bake that was never timed. Goal: measure first (`village --bench`, `--live --profile`), then fix causes: no lowered quality, no skipped content. Result of the measuring: the bake is 60 ms; at 1080p the village is GPU-bound and the slow frames are the far shadow cascades redrawing together; the CPU spends 3.5 ms a frame on 89 000 instance matrices.
