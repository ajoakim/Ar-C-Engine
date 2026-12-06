# 25-05 Summary: planetary feed

Done: `AppSettings.shadows` and `shadow_altitude_m` (default 5000), the pure helper
`shadow_settings_for_altitude` (unit tested: off above the limit, smooth fade, reach grows and is
capped), flags `--shadows` and `--shadow-altitude`. The app only sets the generic
`SceneState::shadows`; engine-render has no planet types.

Evidence: `tests/planet_shadows.rs` renders mountains at 300 m with a low sun: 93589 channels
differ and mean luma falls 155.1 to 149.6; at 20 km the frames are identical on and off.
planet_near_on.png viewed: dune and ridge shadows with soft edges.
