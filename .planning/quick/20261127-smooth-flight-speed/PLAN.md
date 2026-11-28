# Quick: smooth free-flight speed

Problem: recorded flight (flight.path) shows speed halving within 0.5 s five times over relief terrain because speed = clamp(alt*k) uses instantaneous altitude above surface, and Shift switches x4 instantly.

Tasks
1. free_flight.rs: drive speed from exponentially smoothed altitude (tau 1.5 s, reseeded on first update / set_pose / mode change), capped at 3x true altitude; ramp boost with tau 0.3 s.
2. Tests: ridge replay before/after ratio, lag-cap safety, boost monotonic ramp, reseed; update parity test tolerance.
Gates: fmt, clippy -D warnings, cargo test -p planetary-app, -p xtask.
