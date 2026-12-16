# ADR-0122: Cloud cover map tilt: the root cause of the empty noon sky

Status: accepted (Phase 114)

## Context

ADR-0119 recorded that the cloud layer drew nothing in the village at noon and guessed the planet pole above the camera. It was confirmed: a ground scene puts the planet centre straight below the camera (`AtmosphereSettings::ground_scene`), and the cover map is an equirectangular texture whose pole axis is world +Y. The point overhead is therefore the map's pole, where every longitude collapses into one texel row: the whole sky holds one cover value (in practice none) and the erosion noise only roughens cover that exists. Rotating the map by 1 radian in the shader, as a test, made clouds appear at once (overcast at that latitude), which showed the cause.

## Decision

`CloudSettings::map_tilt_rad` (default 0, so planets are unchanged) tilts the map's polar axis away from +Y by rotating the sampling direction about world x (`cloud_uv` in `clouds.wgsl`, uniform `PostUniform::c2`, size 496 to 512 bytes). A ground scene tilts the map so the sky overhead is at a latitude with weather. The village uses 1.4 rad (10 degrees latitude, the humid belt, where the cover map has cumulus and thin cirrus) with coverage 1.4 (coverage is a multiplier on the map's cover, up to 2).

A GPU test (`a_tilted_cloud_map_draws_clouds_where_the_pole_draws_none`) renders a ground sky with tilt 0 and 1.4 and compares pixels against a clear sky.

## Consequences

The tilt is an engine setting, not village code. The shader uses the map unchanged, so the clouds are the planet's map: thin fibrous cumulus, not the large puffy cumulus of the references, and soft because the cloud pass is half resolution. Looking up (the `sky` shot) shows white and grey cloud with blue gaps; looking at the horizon the cloud shell is seen edge on and reads as a pale haze. The layer's cumulus is not tall: the references' towering cumulus is not reached.
