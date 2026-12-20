# Phase 154 summary: cloud shadows at the default azimuth

Root cause: at the village's default azimuth (157.5) and elevation (38) the sun ray crossed no cloud at drift phase 0, so the mask was 1 everywhere (not the window size or offset). The village now starts its sky `CLOUD_PHASE_S` = 450000 s into the drift (planets unchanged). The mask pass marches the erosion octaves (32 samples), the floor is 0.12, extinction is scaled by 3 in the ground march, and the shadow dims the sky's ambient by `CLOUD_SHADOW_AMBIENT_DIM` = 0.3 (CPU twin `cloud_shadow_ambient`, parity row updated). Gallery pair `cloud-shadow-off-on` uses the default azimuth.

Short: the shadow is a broad bank of shade over the town, not distinct dapples; phase is a tuned constant that also sets the sky picture.
