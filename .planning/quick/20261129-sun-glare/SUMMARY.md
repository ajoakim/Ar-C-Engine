# Summary: sun glare and sun size

Changed: `engine-render` (`PostSettings::{sun_glare, sun_size, sun_streaks}`, `GlarePsf`,
`metered_luminance`), `engine-render-wgpu` (uniform +48 bytes to 384, glare pyramid passes, `glare_ms`
timing, `fs_glare_*` shaders, disc size scale in `fs_sky`), `planetary-app` (AppSettings fields, example
flags `--sun-glare`, `--sun-size`, `--sun-streaks`, `orbit_review.rs` env `ARC_ORBIT_GLARE`,
`ARC_ORBIT_SUNSIZE`, `ARC_ORBIT_STREAKS` and poses `sun19_*`), docs (sdk-usage, planetary-app README).

Result: GPU about 0.18 ms at 1080p on the measured GPU (0.29 ms with the first 8-tap upsample, then cut to 6 taps; noisy under other GPU load); the bright
region around a 3 degree sun grew from 4.9 to 10.5 px radius (all channels >= 235), the sun-size x4
disc to 18 px. No glare at night, with the Moon, or with the sun behind the camera (identical images).

Tuning notes: a linear (radiometric) source made the sunset sun invisible and the noon sun huge, so the
source strength is logarithmic in the exposed luminance (documented as perceptual). Streak and ghost
constants were cut by 6x after a first render was not subtle.

Limits: the glare is image-relative (fixed in screen fraction, not in degrees, like a lens), the
low-sun halo at 1080p stays about 2 to 3 degrees, glints on water above the threshold also feed it,
ghost positions assume the screen centre as the optical axis, the Moon has no glare (below threshold).
Visual review sheet: scratchpad `sun19/` (before/after pairs).
