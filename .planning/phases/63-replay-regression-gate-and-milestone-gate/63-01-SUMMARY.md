# 63-01 summary

Shipped: replay traces for break, spin and pocket (bit-for-bit, 13 negative controls); picture gate with three goldens and 12 negative controls and a contact-sheet regeneration script; step benches (16 balls about 30 us, 1,000 bodies about 2 ms per busy step, release); an allocation test (flat live bytes, about 70 allocations per step); the 200-body golden in 3.8 s by optimising physics crates in the dev profile; ADR-0079, `docs/physics-visual-gate.md`, limitations, assumptions and sdk-usage updated.

Deviations: the step is not allocation-free (temporaries remain); stated, not hidden.
