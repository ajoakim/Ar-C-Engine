# Summary 199-01

What changed: `village --closeups`, `--walk`, `--walk-budget`, `--walk-max`, `--occlusion`; `qa.rs` (set, poses, `banding`, `Stats`); `headless::render_poses`; `bench::walk`; `closeups.ron`, `walk.ron`. gpu tests `the_closeup_set_draws_and_the_plaster_is_not_banded` and `the_walk_stays_inside_its_frame_budget` (shard 4); `docs/qa/visual-qa.md`; `.claude/skills/visual-qa/SKILL.md`.

What I saw and measured: Close-ups viewed: wall plaster at 0.5 m was blurry and flat; window boxes were leaf-textured cuboids with cuboid pink flowers; the base course was one flat strip; on the green plaster the patches with straight edges showed at 1 m. The banding detector reads 0.0000 on the real close-ups. Walk (1080p, B580): CPU 9.3 to 10 ms average, GPU 12.1 to 12.6 ms, frame p99 16 to 17 ms; the 5287-frame path has a maximum CPU frame of 23.4 ms and none over 25 ms after the first 100 frames; the windowed 236 ms hitch did not reproduce offscreen.
