# Phase 77 verification

- PHX-01: `physics-core/tests/hop.rs` (27 drops never rise; fails on the old solver with a 58 mm rise at restitution 0.95), `physics-demo/tests/frames.rs` (rebound e^2 within 8 %).
- PHX-02: contacts with `accel == 0` use the original expression (the stack, ball-ball and cushion tests unchanged); changed goldens listed in the summary, each with the picture or hash checked; `physics-demo` and `scripted-demos` tests pass.
- PHX-03: `tests/ball.rs::spin_about_the_line_of_centres...` (control at 0 changes nothing, total spin kept, shared, never past equal); ADR-0094 records why insertion order is not made irrelevant.
- Honest limits: a box that lands on a floor shifts by its first speculative point only; the 60 Hz step still loses some rebound energy to its own discretisation (a 50 mm drop at 0.95 returns 73 %, e^2 is 90 %); ball-ball torsion is off in the shipped pool materials.
