# Phase 77 context

Goal: root-cause the 60 Hz hop (a ball released millimetres above a floor rose higher than it fell, ADR-0073, ADR-0079, ADR-0091 limits), add torsion between two balls, and judge insertion-order independence. Requirements PHX-01..03 (ADR-0094).

Finding: not a slop interaction. The restitution pass reflected the closing speed after the substep's gravity, which overstates the impact speed (twice for a 3 mm drop) and placed the rebound from the start of the substep instead of the touch. `tests/hop.rs` reproduces it in the bare engine (restitution 0.95, 3 mm drop, 58 mm rise).
