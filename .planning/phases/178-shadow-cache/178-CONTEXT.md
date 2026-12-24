# Phase 178: shadow cache and light cost

Profile (release, B580, 1080p): cascades 10.8 ms, local tiles 2800 of 4900 draws. Scope: `ShadowCache`, `LocalShadowCache`, backend layer skipping, exact lit-shader early-outs, cluster range, parallel instance extraction, one uniform write. Defaults leave planets and tests unchanged.
