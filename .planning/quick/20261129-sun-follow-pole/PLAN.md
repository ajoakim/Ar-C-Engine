# Quick: sun continuity at the poles, real-time sun and moon

Report with screenshots: two nearly identical views over Antarctica (alt 6982 km and 6891.6 km) are lit
differently (dark terminator and orange limb against full daylight), so "not sure the sun position works".
Follow-up requirement: match the sun, the moon and the sky to the current UTC date and time and update as
the time ticks.

Root cause
- The default follow sun derives its azimuth from a reference axis that switches from `Y` to `Z` where
  `|up.y| > 0.99` (8 degrees from a pole): the direction jumps by up to 90 degrees for a tiny camera move,
  and east and north are ill-conditioned there. A follow sun also has no night side, which contradicts the
  HDR atmosphere, terminator and glint look.

Design
1. Follow sun: a fixed elevation with a continuous azimuth is impossible on a sphere (no nonvanishing
   continuous tangent field), so inside 20 degrees of a pole the horizontal part shrinks by a smoothstep to
   zero and the sun reaches the zenith at the pole. Identical outside the caps (goldens, descent target).
2. Sun modes: `auto` (default: real-time sky for a dataset planet, fixed subsolar 10 N 5 W with the HDR
   chain, headlight otherwise), `utc`, `follow`, `fixed`, `subsolar`, `cycle[:minutes]`; `--utc`,
   `--time-scale`. Path header stores the mode, start instant and scale (v1 files still read).
3. Ephemeris module (Meeus ch. 12, 25, 47, 48; pure, no clock), world-axes conversion by sidereal angle.
4. Render: moon disc (true size, topocentric direction, phase lighting, through the atmosphere), moonlight
   on the night floor, stars turned by the sidereal angle (two uniform vec4).
5. Readout in the window title; ADR-0027; docs literals; harness poses (`sun17_*`, `ARC_ORBIT_SUN`).

Tests: continuity property test over poles and sphere, elevation outside caps, parse, cycle determinism,
default selection, replay header resolution, header round trip, ephemeris against published values
(Meeus examples, GMST, solstices, new and full moons, no NaN 1900 to 2100). Ignored GPU renders of the
pole poses with both suns, the Antarctica pair, full moon, crescent dusk and a Reykjavik sunrise.

Gates: fmt, clippy -D warnings, tests of the touched crates, xtask tests, deny, check-deps, check-canary,
mesh ratio, strict descent (procedural and dataset).
