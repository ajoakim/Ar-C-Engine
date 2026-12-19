# Phase 145: physical haze over the land (context)

Goal (VEG-05): the distant forest is cooler and hazier than reference 8 (VEG-04 of v1.27 was not met). Find the cause by measurement and fix it; planets unchanged.

Decision: mean colours of far forest in aerial.png (hue 160, reference 8: 114 to 149) against the same render with the aerial perspective off (hue 133) and with the daylight sky boost off (hue 147) showed the boost on `sun_irradiance` (up to 2, for the camera's pale sky) also doubled the in-scatter over the land. `AtmosphereSettings::aerial_inscatter_gain` (default 1) scales the in-scatter of geometry pixels; the village sets `sky::haze_gain`. ADR-0141.
