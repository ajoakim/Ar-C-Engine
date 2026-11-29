# Summary: sun continuity at the poles, real-time sun and moon

Changed: `planetary-app` (`lib.rs` sun modes and follow sun, new `ephemeris.rs`, `flight_path.rs` header modes,
example flags `--sun auto|utc|follow|fixed|subsolar|cycle`, `--utc`, `--time-scale`, tests, `orbit_review.rs`
poses `sun17_*` and `ARC_ORBIT_SUN`), `engine-render` (`MoonSettings`, `sidereal_angle`), `engine-render-wgpu`
(uniform +32 bytes, moon disc, moonlight, star rotation in the composite pass), `engine-sdk` re-export, docs
(sdk-usage, planetary-app README, limitations, ADR-0027).

Root cause of the report: the follow sun switched its azimuth reference axis 8 degrees from a pole (jumps of
up to 90 degrees) and had no night side. Fix: smooth polar caps (20 degrees, sun climbs to the zenith at the
pole; outside the caps bit-identical, so goldens and descent benches are unchanged); the harness `follow` was
also corrected to evaluate the headlight sun per pose.

Defaults: dataset planet = real-time sky (`utc`, current UTC from the example, advancing in real time);
procedural with HDR chain = fixed subsolar 10 N 5 W; procedural without post = headlight (goldens unchanged).
Replays take the sun from the path header (v1 files still read).

Verification: ephemeris tests (Meeus examples, GMST, solstices and equinox, new and full moons, 1900 to 2100
no NaN); continuity property test; ignored GPU sheets in the scratchpad `sun17` folder. Gates: fmt, clippy
-D warnings (workspace), tests of the touched crates, xtask tests, deny, check-deps, check-canary, mesh ratio
(PASS), strict descent procedural and dataset (PASS).

Limits: see ADR-0027 (accuracy 0.01 / 0.1 to 0.3 degrees, UTC as UT1, no leap seconds, no eclipses, moon is a
sky disc, follow sun rises to the zenith within 20 degrees of a pole).
