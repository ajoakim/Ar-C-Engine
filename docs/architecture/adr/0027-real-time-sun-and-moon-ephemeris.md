# ADR-0027: Real-time sun and moon ephemeris, follow sun at the poles

- Status: proposed (until the user has flown it)
- Date: 2026-11-29
- Requirement/Phase: quick task 17 (follow-up of Phase 15)

## Context

Two views over Antarctica a few kilometres apart were lit completely differently (a dark terminator and an orange limb in one, full daylight in the other). The default follow sun builds its azimuth from a reference axis that switches at 8 degrees from a pole, so the direction jumped by up to 90 degrees for a tiny camera move. A follow sun also has no night side, which contradicts the atmosphere, terminator and glint of the HDR chain. The user then asked for the sun, the moon and the sky to match the current UTC date and time and to move as time passes.

## Decision

1. **Follow sun, continuous at the poles.** A fixed elevation with a continuous azimuth cannot exist on a whole sphere (a sphere has no continuous nonzero tangent field). The azimuth still points to the north pole, but inside 20 degrees of either pole the horizontal part of the sun is scaled by a smoothstep that reaches zero at the pole, so the sun climbs to the zenith exactly there. The direction is continuous everywhere (tested: sun angle over camera angle below 12 over rings and neighbours around both poles and the whole sphere), the elevation is exactly 35 degrees outside the caps, and the scripted descent target and all procedural goldens are bit-identical (they are far from the poles).
2. **Sun modes.** `auto` (default) resolves to the real-time sky for a dataset planet, to a fixed sun at the subsolar point 10 N, 5 W for a procedural planet with the HDR chain, and to the old headlight follow sun otherwise (goldens, benches). `utc`, `follow`, `fixed:x,y,z`, `subsolar:lat,lon` and `cycle[:minutes]` are explicit. `--utc <ISO-8601>` and `--time-scale <x>` select `utc` when no other sun is given.
3. **Ephemeris** (`planetary_app::ephemeris`, pure, no clock). Unix seconds in UTC give a Julian date; the sidereal angle is the IAU 1982 expression (Meeus, "Astronomical Algorithms", 12.4); the sun is the low-accuracy solar coordinates of Meeus chapter 25; the moon is the 32 principal longitude and distance terms and 14 latitude terms of Meeus chapter 47 (Chapront-Touze and Chapront, ELP 2000-82) with the additive terms; phase angle and illuminated fraction after chapter 48. Equatorial inertial vectors are rotated by the sidereal angle into the world axes (polar axis +Y, longitude 0 at +X, east towards -Z).
4. **Time.** The sky instant is `start + scale * simulation time`. Only the flight example reads the system clock (`SystemTime`, one function), and only for windowed runs; the library takes `AppSettings::utc_start` (default J2000 noon), so tests, headless runs and benchmarks never read a clock. Recorded paths write `sun=utc:<start>,<scale>` (or `cycle:<minutes>`); the replay sets the sun from the header and the recorded sample time, so replays reproduce the sun, the moon and the stars. Version 1 files still read.
5. **Moon and stars.** The moon is a sky-layer disc in the composite pass at infinity: true topocentric direction (the parallax from the camera, up to a degree from the ground, is applied on the CPU in f64), true angular size, Lommel-Seeliger shading from the sun direction (flat at full moon, correct crescent and orientation), albedo 0.12 with soft procedural maria, seen through the atmosphere like the sun disc (reddened near the horizon) and hidden by terrain and the planet. A faint blue-grey moonlight, scaled by the illuminated fraction and by the moon's elevation, is added to the night floor of lit surfaces. The star field is turned by the sidereal angle.
6. **Readout.** The window title shows the UTC time, the sun elevation at the camera and the moon phase.

## Consequences

- Accuracy (tested against Meeus's worked examples and published phases): sun longitude and declination about 0.01 degrees; moon longitude and latitude 0.1 to 0.3 degrees (truncated series, no nutation, no aberration), distance 0.1 percent; sidereal angle 1e-4 degrees. Phase instants agree to the longitude difference within 0.6 degrees (about an hour).
- UTC is used as UT1 (they differ by under 0.9 s, 0.004 degrees of rotation) and TT as UTC plus a constant 69.184 s (the 2026 value); no leap second table, so instants far from 2026 are off by a few tens of seconds in the moon's position (0.05 degrees at most). No polar motion, no precession model beyond the date-of-equinox formulas, no eclipses (the moon casts no shadow and the planet's shadow does not darken the moon), no libration (the maria are a fixed pattern in the sky frame), no earthshine.
- A dataset planet is Earth by definition here; a procedural planet has no real-time sky and keeps the old suns.
- The moon is a sky effect, not geometry: it has no depth, cannot be flown to, and from deep space (beyond the moon's orbit) its parallax would be wrong.
- Follow sun elevation is not constant within 20 degrees of a pole (it rises to 90 degrees at the pole).
