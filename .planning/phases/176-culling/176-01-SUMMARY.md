# Plan 176-01 summary

Done. Found on the way: the first version wrote the frame uniforms of the cascade and light passes into the same slots (a `write_buffer` lands before any GPU work of the frame), so cascades were culled with the light's frustums; the bit-identity test caught it (cascades then cost 9.8 ms, not the 1.2 ms first measured). Results in ADR-0149.
