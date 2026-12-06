# 24-05 Summary: depth pyramid and two-phase occlusion cull (off by default)

- `hzb_init.wgsl` (depth to R32Float level 0, half size, 2x2 minimum) and `hzb_down.wgsl` (min of 2x2 per level); `instance_cull.wgsl` modes 1 (visible last frame) and 2 (pyramid test, appends the newly visible, writes the per-instance state). Graph passes `depth-pyramid`, `occlusion-cull` and `instance-draw-late` exist only with `InstanceSettings::occlusion` (needs the GPU cull); default off.
- Test scene: a wall (an ordinary item) with a 24x24 field of cubes behind it and a row beside it. With occlusion off 588 instances are drawn (frustum only); with it on 35 are drawn, and the two images are pixel-identical (max channel difference 0). Also passes on the all-off device.
- Executor checkpoint (done): both PNGs VIEWED with the Read tool: `C:/development/gate-target/phase24/png/hzb_off.png` and `hzb_on.png` (wall in front, side cubes visible, identical); culled counts recorded above.
- Baselines re-run: green (`base-after-core.log`).
