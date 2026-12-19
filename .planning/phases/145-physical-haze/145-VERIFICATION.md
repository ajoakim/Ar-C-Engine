# Phase 145 verification

- Measured boxes of aerial.png (farR 1100,290 to 1280,330): before hue 160 sat 0.28 val 0.44, after hue 147 sat 0.27 val 0.43; reference 8 hill: hue 114 to 149, sat 0.32, val 0.39 to 0.47.
- Tests: `engine-render` `the_in_scatter_gain_defaults_to_one_and_must_be_sane`, `gpu_atmosphere::the_in_scatter_gain_scales_the_haze_over_geometry_only` (hardware adapter), village `the_haze_gain_undoes_the_daylight_sky_boost_and_is_plain_below`.
- Planet: `replay_dump` of `flight.path`, 33 PNGs before and after, identical.
- aerial.png and castle.png looked at full size: the forest is green and darker, close to reference 8. Cooler than the photograph in the unhazed hue.
