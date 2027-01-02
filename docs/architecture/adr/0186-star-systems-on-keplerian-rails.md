# ADR-0186: star systems on Keplerian rails, compressed orbits, system clock

Status: accepted (v1.46, Phase 208)

The solar-system milestone needs bodies that move, identically on every platform, without the engine core
learning what a star or a planet is.

Decisions:
- `planetary-core::system` holds the data (`StarSystem`, `Body`, `Orbit`), the solver and `SystemClock`. Nothing
  in `crates/` changes.
- Bodies move on rails: Keplerian elements with linear rates per century, no gravity integration. Sol is authored
  data (JPL approximate elements for the planets, Meeus mean elements for the Moon). Seeded systems later produce
  the same types.
- The solver uses `+ - * /`, `sqrt` and exact range reduction only (ADR-0008), with its own sine and cosine, so
  positions are pinned bit for bit.
- User decision: orbit distances are compressed, with fast-travel. Only orbits around the central star are scaled,
  by one uniform factor (`SOL_HELIOCENTRIC_SCALE` = 0.1): directions between planets and their phases stay true,
  and satellite orbits stay real (the Moon stays 384 400 km from Earth). The data is physical; the factor is an
  argument of `position_m`. A square-root law was rejected because it changes the sky.
- User decision: gas and ice giants are orbit-only at first (`BodyKind::Giant`, no landing).
- `SystemClock` is fed `Timeline::game_dt`, which gives pause and single-step. The rate lives in the clock because
  the timeline caps its scale at 1e6 and playback goes to years per second.

Consequences and limits:
- A renderer must take a body's apparent size and irradiance from the physical distance (`scale` 1.0); at 0.1 the
  Sun would otherwise look ten times too large.
- Elements are fit for 1800-2050. Far outside it positions stay finite and plausible but are not accurate.
- "Earth" is the Earth-Moon barycentre (about 4700 km from Earth's centre). The Moon has no periodic terms (about
  2 degrees). Uranus and Neptune reach the published accuracy relative to the solar system barycentre; from the
  Sun they are about 1.1e6 km (under 0.05 percent) off.
- No rotation, axial tilt, or moons other than Earth's.
