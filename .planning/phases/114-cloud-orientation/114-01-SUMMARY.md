# Phase 114: Cloud orientation

Root cause of the empty noon sky found and fixed in the engine (ADR-0122): a ground scene stands at the pole of the equirectangular cloud cover map, where the whole sky holds one texel. `CloudSettings::map_tilt_rad` tilts the map (shader `cloud_uv`, uniform `PostUniform::c2`); the village tilts it by 1.4 rad with coverage 1.4. Confirmed first by a throwaway rotation in the shader, then by renders of the new `sky` shot (tilt 0.75 and 1.1 gave overcast or faint cloud, 1.4 with coverage 1.4 gave white cloud with blue gaps).
