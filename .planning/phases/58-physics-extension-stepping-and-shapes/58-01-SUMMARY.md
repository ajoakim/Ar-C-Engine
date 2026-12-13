# 58-01 Summary

`extensions/physics/physics-core`: `World` of `Body` (sphere, box, static plane), `f64`, semi-implicit Euler with gravity, damping, an explicit gyroscopic term and a quaternion normalised by `sqrt`; `World::advance(&FrameTime)` takes the fixed ticks the engine `Timeline` reports (`World::timeline_config` aligns the step; the cap is the Timeline's `max_fixed_per_frame`); `state_hash` (FNV-1a over bit patterns) with a pinned golden after 1,000 steps; `DebugDraw` (lines, spheres, boxes, planes, contact points). Tests: free fall equals the discrete closed form to 1e-9 and the continuous one within `g t dt / 2`; spin about a principal axis within `(w dt)^3 / 12` per step; two runs equal; timeline irregular frames and cap; invalid input; source scan banning clocks, hash maps, threads and libm calls; manifest pin.

`extensions/physics/physics-demo` (ADR-0074): CPU ray tracer over `DebugDraw`, `physics_frames` example, `docs/images/physics/falling_ball_sheet.png` (six frames of a 3 m drop with a height ruler and shadow), read and adjusted (the first version fell too little, had no height reference and a distant camera). ADR-0073 accepted.

Not done: collisions (Phase 59), solver (Phase 60), implicit gyroscopic step, a live window.
