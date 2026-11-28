# Summary: smooth free-flight speed

Changed extensions/planetary/planetary-app/src/free_flight.rs and tests/free_flight.rs.

- Speed law now uses an exponentially smoothed altitude (ALTITUDE_SMOOTHING_TAU = 1.5 s), capped at ALTITUDE_LAG_CAP = 3x the true altitude (so approaching terrain still slows the camera; ground-clearance clamp unchanged). Symmetric smoothing plus cap chosen over an asymmetric smoother because the complaint covers both drops and rises; the cap bounds the ram risk.
- Boost multiplier ramps with BOOST_RAMP_TAU = 0.3 s (blend 0..1 of 1..params.boost).
- Reseed (no lag, boost taken as is) on first update, set_pose, toggle_mode / set_mode change.
- New `FreeFlight::speed()` getter.
- Synthetic 5 km ridge replay: max speed ratio per 0.5 s 2.245 before, 1.098 after.
- aligned_parity test now uses constant speed / boost 1.0 (the speed law legitimately differs from PlanetaryCamera); geometry parity still exact.
- Not fixed (not mine): zz_look.rs clippy error and workspace fmt diffs in planetary-core (other agent's files).
