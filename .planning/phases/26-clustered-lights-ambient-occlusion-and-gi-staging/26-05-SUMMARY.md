# 26-05 Summary: probe volume (GI stage one)

- `engine-render/src/probe.rs`: `ProbeVolume`, `bake_probe_volume`, `Occluder`, `ProbeFrame`, `ProbeSettings`; lit shader `probe_ambient`/`ambient_at` (trilinear L1) behind `ext.mode.w`; SDK `SceneState::probes` + `probe_settings`; ADR-0039 stages GI.
- Evidence: baked uniform sky = constant ambient (< 0.02), roof darkens the probe below it; GPU render equals the CPU `evaluate` within 0.51/255; picture `probes_on`/`probes_off` shows the shade under a roof against the flat constant ambient; probe ambient also compiles and renders on WARP.
