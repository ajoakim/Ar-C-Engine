# 28-03 Summary: Conventional outdoor scene, aerial perspective, sky continuity, sunsets

Requirements: ATM-03, ATM-05

`aerial_distance_scale` (uniform slot `a_ozone2.y`, 1.0 bit-identical) scales the geometry path of the aerial perspective in `fs_sky`; `basic_scene --atmosphere [--sun-elevation deg] [--aerial-scale k] [--compute-atmosphere]` puts the ground scene under a time-of-day sun whose colour and ambient come from `AtmosphereTables::sun_light` (transmittance, planet shadow, sky irradiance), with the planet centre following the camera each frame. `gpu_atmosphere.rs` (hardware only): haze grows monotonically with distance and keeps near geometry unchanged, pixel change across the atmosphere top at 100 km is the same as 4 km either side (0.185 vs 0.19 per km), the floor in the planet's shadow (sun at -15 degrees) is below 15 percent of the day floor (measured 0), and the sun patch reddens from 20 to 3 degrees. PNGs viewed: aerial_off/aerial_on (six boxes from 100 m to 12 km fading into the horizon), sky_h0..h6 (limb from 90 to 110 km), sunset_0..4 (20, 8, 3, 0, -3 degrees), skyview_single_over_multi (multiple scattering roughly doubles the sky-view mean).

Note: the sun disc itself tone-maps to a small white dot at every elevation (no sun bloom/glare in this chain at default settings); its colour is reported through the 9x9 patch around it.

Commit: feat(28): aerial perspective distance scale, time-of-day sun in basic_scene and conventional atmosphere tests (ATM-03, ATM-05)
