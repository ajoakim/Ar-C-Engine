# Quick: bigger sun (veiling glare)

Report: "the sun seems small". The disc is drawn at its true angular size (0.53 degrees, about 9 px at
1080p in a 60 degree field) with only the 13-tap bloom, whose Karis weighting compresses the sun to
about 1 before blurring, so a radiance of tens of thousands adds almost no halo. Photographs and the
eye show a blown-out disc with a wide veiling glare.

Findings in code
- The disc radiance is already physical (`E / (pi r^2)`, about 46000 for E = pi); it is not the cause.
- Auto exposure already clamps each metering sample to luminance 4 and measures before any glare is
  added, so the sun cannot pull the exposure down (CPU mirror `metered_luminance` + test).

Design
1. Glare pyramid in the post chain after the auto exposure, before the bloom: source pass (quarter
   size, 4x4 box, energy above 8x display white, strength logarithmic in the exposed luminance),
   six levels with the 13-tap down filter, each level scaled by the ratio of its power-law PSF
   weight (`GlarePsf`, tail 2.5, total 0.18 of the source level), tent-like hexagon upsample, final
   additive pass into the HDR composite. Skipped on the CPU when no atmosphere, glare 0, or the sun
   is behind the camera or outside the frame by 1.5x.
2. Optional streaks and ghosts in the final pass (`--sun-streaks`, default off).
3. `--sun-glare <scale>` (default 1, 0 off), `--sun-size <scale>` (default 1 true size, artistic
   above 1), `--sun-streaks`; AppSettings and PostSettings fields; docs and USAGE.
4. Tests: PSF weights (monotone, normalised), metering vs a sun pixel, uniform block and size,
   level counts, validation; ignored GPU test (bright radius grows, no glare behind the camera or at
   night, size multiplier, glare ms at 1080p).
5. Visual review of before/after poses (sunset, sunrise coast, limb sunrise, high sun, night).
